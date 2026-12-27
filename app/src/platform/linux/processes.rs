//! Whether the process that left a file is still there, and how to run another program without waiting for
//! it for ever.

use crate::Fallible;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::io::{ErrorKind, Read};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A start in clock ticks since the computer started is far smaller than this: it would be more than thirty
/// years on. Anything larger is some other kind of time.
const SENSIBLE: u64 = 100_000_000_000;
/// How much is read of what a program says, in bytes.
const LONGEST_LINE: u64 = 256;
/// How often it looks at whether a program has ended.
const LOOK: Duration = Duration::from_millis(10);

/// The state of a process and when it started, from the text of its stat file. Its name comes before them,
/// in parentheses, and may have anything in it: more parentheses and spaces too.
fn parse_stat(text: &str) -> Option<(char, u64)> {
    let (_, after) = text.rsplit_once(')')?;
    let mut fields = after.split_ascii_whitespace();
    let state = fields.next()?.chars().next()?;
    // Field 22, and the state was field 3.
    let start = fields.nth(18)?.parse().ok()?;
    Some((state, start))
}

/// When a process started, in clock ticks since the computer did, if it is still there. One that has ended
/// and waits to be collected is not.
pub(super) fn start_of(pid: u32) -> Option<u64> {
    let text = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let (state, start) = parse_stat(&String::from_utf8_lossy(&text))?;
    (!matches!(state, 'Z' | 'X')).then_some(start)
}

/// When the computer started, in seconds since 1970.
fn boot_time() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    text.lines().find_map(|line| line.strip_prefix("btime ")?.trim().parse().ok())
}

fn ticks_per_second() -> u64 {
    // SAFETY: it only gives a number.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    u64::try_from(ticks).ok().filter(|it| *it > 0).unwrap_or(100)
}

/// Whether it had started by the time that the file was written, with a couple of seconds to spare.
fn was_born_before(born: u64, written: SystemTime) -> bool {
    let written = written.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() + 2;
    boot_time().is_some_and(|boot| boot + born / ticks_per_second() <= written)
}

/// Whether the process that left a file is still open. Closing its window leaves the file behind, and
/// process numbers get reused: it is the same one if it started when the file says. Failing that, one that
/// started after the file was last written is some other.
pub fn is_open(pid: u32, start: Option<&str>, written: SystemTime) -> bool {
    // Were it ever written in some other way, it is as if it was not there.
    let start = start.and_then(|it| it.parse::<u64>().ok()).filter(|it| *it < SENSIBLE);
    match (start_of(pid), start) {
        (None, _) => false,
        (Some(born), Some(start)) => born == start,
        (Some(born), None) => was_born_before(born, written),
    }
}

// ── Running another program ──────────────────────────────────────────────────

/// A file that has just been written may still be open in a child that another thread is starting, and then
/// Linux does not run it yet. It takes no time.
fn spawn_patiently(command: &mut Command) -> std::io::Result<Child> {
    for _ in 0..50 {
        match command.spawn() {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(LOOK);
            }
            told => return told,
        }
    }
    command.spawn()
}

/// The first line that comes out, or as much of it as there is by then.
fn first_line(out: &mut ChildStdout, deadline: Instant) -> Fallible<String> {
    let mut line = Vec::new();
    let mut out = out.take(LONGEST_LINE);
    while !line.contains(&b'\n') {
        let rest = deadline.saturating_duration_since(Instant::now());
        if rest.is_zero() {
            return Err("it says nothing".into());
        }
        let rest = Timespec { tv_sec: rest.as_secs() as _, tv_nsec: rest.subsec_nanos() as _ };
        let mut waited = [PollFd::new(out.get_ref(), PollFlags::IN)];
        if poll(&mut waited, Some(&rest))? == 0 {
            continue;
        }
        let mut piece = [0; 64];
        match out.read(&mut piece)? {
            0 => break,
            length => line.extend_from_slice(&piece[..length]),
        }
    }
    let line = String::from_utf8_lossy(&line);
    Ok(line.lines().next().unwrap_or_default().to_string())
}

fn wait_until(child: &mut Child, deadline: Instant) -> Fallible<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            return Err("it does not end".into());
        }
        std::thread::sleep(LOOK);
    }
}

/// Runs a program that only has something short to say: whether it went well, and its first line. One that
/// takes too long is stopped.
pub(super) fn run_briefly(command: &mut Command, patience: Duration) -> Fallible<(bool, String)> {
    let deadline = Instant::now() + patience;
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = spawn_patiently(command)?;
    let mut out = child.stdout.take().ok_or("it cannot be heard")?;
    let told = first_line(&mut out, deadline)
        .and_then(|line| Ok((wait_until(&mut child, deadline)?.success(), line)));
    if told.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_start_past_a_name_with_anything_in_it() {
        let stat = "42 (a) b (c d) ) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 987654 20 21";
        assert_eq!(parse_stat(stat), Some(('S', 987_654)));
        assert_eq!(parse_stat("42 (short) S 1 2"), None);
        assert_eq!(parse_stat("nothing like it"), None);
    }

    #[test]
    fn this_process_is_open_and_another_with_its_number_is_not() {
        let pid = std::process::id();
        let start = start_of(pid).expect("it finds itself");
        assert!(is_open(pid, Some(&start.to_string()), UNIX_EPOCH));
        assert!(!is_open(pid, Some(&(start + 5).to_string()), SystemTime::now()));
        assert!(is_open(pid, None, SystemTime::now()));
        assert!(!is_open(pid, None, UNIX_EPOCH), "it started after the file was written");
        assert!(is_open(pid, Some("1798262929430"), SystemTime::now()), "some other kind of time");
        assert!(is_open(pid, Some("Fri Dec 25"), SystemTime::now()), "some other kind of time");
    }

    #[test]
    fn a_closed_one_is_closed_even_before_it_is_collected() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        let deadline = Instant::now() + Duration::from_secs(10);
        while start_of(pid).is_some() {
            assert!(Instant::now() < deadline, "it never ended");
            std::thread::sleep(LOOK);
        }
        assert!(!is_open(pid, None, SystemTime::now()), "nobody has collected it yet");
        child.wait().unwrap();
        assert!(!is_open(pid, None, SystemTime::now()));
        assert!(!is_open(u32::MAX, None, SystemTime::now()));
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn hears_the_first_line_of_a_short_program() {
        let patience = Duration::from_secs(10);
        let told = run_briefly(&mut shell("echo one; echo two"), patience).unwrap();
        assert_eq!(told, (true, "one".into()));
        let told = run_briefly(&mut shell("printf half; exit 3"), patience).unwrap();
        assert_eq!(told, (false, "half".into()));
        let (_, long) = run_briefly(&mut shell("yes | tr -d '\\n' | head -c 9000"), patience)
            .unwrap_or_default();
        assert!(long.len() <= LONGEST_LINE as usize);
    }

    #[test]
    fn does_not_wait_for_ever() {
        let start = Instant::now();
        let patience = Duration::from_millis(300);
        assert!(run_briefly(&mut shell("exec sleep 60"), patience).is_err());
        assert!(run_briefly(&mut shell("echo hello; exec sleep 60"), patience).is_err());
        // What it leaves behind holds its end of the pipe.
        assert!(run_briefly(&mut shell("sleep 5 & wait"), patience).is_err());
        assert!(start.elapsed() < Duration::from_secs(4));
        assert!(run_briefly(&mut Command::new("/no/such/thing"), patience).is_err());
    }
}
