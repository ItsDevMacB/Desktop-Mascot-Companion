//! Putting a new version in the place of this one. The file of the program changes in one go, and the old
//! one is kept until the new one has been running for a while: if it never comes, it goes back.

use super::{folders, processes};
use crate::release::Version;
use crate::Fallible;
use std::fs::{self, File, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// Left by the packages. With it, what is under /usr is theirs to change.
const PACKAGE_MARK: &str = "/usr/share/desk-buddy/package";
/// How long the new one gets to say its version.
const PROBE: Duration = Duration::from_secs(10);
/// Once it has been running for this long, the one before is not needed any more. Shorter than the wait
/// before the first look for another version.
const SETTLED: Duration = Duration::from_secs(30);
/// Where no folder can ever be made.
const NOWHERE: &str = "/dev/null";

/// The one that has taken the place of this one, until it is known to have made it.
static HEIR: Mutex<Option<Child>> = Mutex::new(None);
/// Whether this one has put another one in its place, or is at it.
static IS_PUTTING: AtomicBool = AtomicBool::new(false);

/// Where the program is. It has to be asked for at the very start: once the file has been replaced, Linux
/// says of the one that is running that it was deleted.
pub(super) fn program() -> Option<&'static Path> {
    static PROGRAM: OnceLock<Option<PathBuf>> = OnceLock::new();
    PROGRAM
        .get_or_init(|| {
            std::env::current_exe()
                .map_err(|error| crate::log(&format!("it does not know where it is: {error}")))
                .ok()
        })
        .as_deref()
}

/// Whether it is this program that keeps itself up to date: not if a package put it there, and only if it
/// may write in its folder, which is what renaming takes.
fn is_ours(program: &Path, mark: &Path) -> bool {
    let is_packaged =
        program.starts_with("/usr") && !program.starts_with("/usr/local") && mark.exists();
    let may_write = program.parent().is_some_and(|folder| {
        use rustix::fs::Access;
        rustix::fs::access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok()
    });
    !is_packaged && may_write
}

/// What the file of this system is called in latest.json. Nothing if somebody else keeps it up to date.
pub fn parcel() -> Option<&'static str> {
    let name = if cfg!(target_arch = "x86_64") {
        "linux-x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "linux-aarch64"
    } else {
        return None;
    };
    is_ours(program()?, Path::new(PACKAGE_MARK)).then_some(name)
}

/// ~/.cache/desk-buddy/updates. Never a folder where others could change what has been checked.
pub fn download_folder() -> PathBuf {
    let home = folders::cache_folder().or_else(folders::runtime_folder);
    home.unwrap_or_else(|| NOWHERE.into()).join("updates")
}

/// Next to the program, in the same file system, so that it can be renamed. With a dot: nobody wants to see
/// it.
fn beside(program: &Path, what: &str) -> PathBuf {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    program.with_file_name(format!(".{name}.{what}"))
}

/// The names of a folder get to the disk on their own time. This is now.
fn settle(program: &Path) {
    if let Some(folder) = program.parent().and_then(|folder| File::open(folder).ok()) {
        // Some file systems have no way to ask for it.
        let _ = folder.sync_all();
    }
}

/// Runs the new file just to ask for its version: it finds out, before anything changes, that it is broken,
/// that it is for another processor or that programs cannot be run from that folder.
fn probe(new: &Path) -> Fallible {
    let (is_success, line) = processes::run_briefly(Command::new(new).arg("--version"), PROBE)?;
    let version = line.strip_prefix("desk-buddy ").and_then(Version::parse);
    match version.filter(|_| is_success) {
        Some(version) if version > Version::own() => Ok(()),
        Some(version) => Err(format!("it is version {version}, which is not newer").into()),
        None => Err("it does not say which version it is".into()),
    }
}

/// Leaves a copy of the file next to the program, whole and on the disk, and checks that it runs.
fn prepare(file: &Path, new: &Path) -> Fallible {
    let _ = fs::remove_file(new);
    fs::copy(file, new)?;
    fs::set_permissions(new, Permissions::from_mode(0o755))?;
    File::open(new)?.sync_all()?;
    probe(new)
}

/// There is a whole program under its name at any moment, even if the power goes.
fn swap(new: &Path, program: &Path) -> Fallible {
    let old = beside(program, "old");
    let _ = fs::remove_file(&old);
    // Another name for the same file, which takes no room. Some file systems have no such thing.
    fs::hard_link(program, &old).or_else(|_| fs::copy(program, &old).map(drop))?;
    fs::rename(new, program)?;
    settle(program);
    Ok(())
}

/// Puts `file` where the program is, keeping the one that was there.
fn put(file: &Path, program: &Path) -> Fallible {
    let new = beside(program, "new");
    let done = prepare(file, &new).and_then(|()| swap(&new, program));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

/// As it was.
fn go_back(program: &Path) -> std::io::Result<()> {
    fs::rename(beside(program, "old"), program)?;
    settle(program);
    Ok(())
}

/// Starts it as the desktop would, on its own: nothing of this one goes with it.
fn launch(program: &Path) -> std::io::Result<Child> {
    let mut command = Command::new(program);
    command.arg("start").current_dir(folders::home().unwrap_or_else(|| "/".into()));
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // SAFETY: between the fork and the exec it only asks for a session of its own, which is one call to the
    // system that takes no memory and no lock.
    unsafe {
        command.pre_exec(|| {
            rustix::process::setsid()?;
            Ok(())
        });
    }
    command.spawn()
}

/// Puts it in its place and starts it. From then on, this one has to leave.
pub fn install(file: &Path) -> Fallible {
    let program = program().filter(|_| parcel().is_some());
    let program = program.ok_or("it is not up to this program to replace itself")?;
    IS_PUTTING.store(true, Ordering::Relaxed);
    put(file, program)?;
    match launch(program) {
        Ok(child) => {
            *HEIR.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
            // What has been brought is in its place.
            let _ = fs::remove_file(file);
            Ok(())
        }
        Err(error) => {
            go_back(program)?;
            Err(error.into())
        }
    }
}

/// The new one never came: this one goes back to where it was.
pub fn take_back() {
    // Only what this one has put there: what is left from another time may be older than this.
    let Some(mut heir) = HEIR.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    // It is stuck, or it has ended already.
    let _ = heir.kill();
    let _ = heir.wait();
    let Some(program) = program() else { return };
    if let Err(error) = go_back(program) {
        crate::log(&format!("the version from before cannot be put back: {error}"));
    }
}

/// What a change of version leaves next to the program.
fn leftovers(program: &Path) -> impl Iterator<Item = PathBuf> {
    let both = [beside(program, "old"), beside(program, "new")];
    both.into_iter().filter(|it| it.exists())
}

/// Once it has been running for a while, the one before goes.
pub(super) fn tidy_up() {
    let Some(program) = program() else { return };
    if leftovers(program).next().is_none() {
        return;
    }
    let wait = move || {
        std::thread::sleep(SETTLED);
        // Unless this one has been replaced in the meantime: then they are its own way back.
        if !IS_PUTTING.load(Ordering::Relaxed) {
            leftovers(program).for_each(|it| {
                if let Err(error) = fs::remove_file(&it) {
                    crate::log(&format!("{} stays: {error}", it.display()));
                }
            });
        }
    };
    if let Err(error) = std::thread::Builder::new().name("tidying".into()).spawn(wait) {
        crate::log(&format!("no thread for tidying up: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own with a program in it, which goes away with it.
    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let folder = format!("desk-buddy-install-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("desk-buddy"), "the old one").unwrap();
            Self(folder)
        }

        fn program(&self) -> PathBuf {
            self.0.join("desk-buddy")
        }

        /// A new version: a script that does that.
        fn arrives(&self, does: &str) -> PathBuf {
            let file = self.0.join("arrived");
            fs::write(&file, format!("#!/bin/sh\n{does}\n")).unwrap();
            file
        }

        fn read(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.0.join(name)).ok()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, Permissions::from_mode(0o755));
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_newer_one_takes_its_place_and_the_old_one_is_kept() {
        let place = Place::new("newer");
        let file = place.arrives("echo desk-buddy 99.0.0");
        put(&file, &place.program()).unwrap();
        assert!(place.read("desk-buddy").unwrap().contains("99.0.0"));
        assert_eq!(place.read(".desk-buddy.old").as_deref(), Some("the old one"));
        assert_eq!(place.read(".desk-buddy.new"), None);
        let mode = fs::metadata(place.program()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert_eq!(leftovers(&place.program()).count(), 1);
        go_back(&place.program()).unwrap();
        assert_eq!(place.read("desk-buddy").as_deref(), Some("the old one"));
        assert_eq!(leftovers(&place.program()).count(), 0);
    }

    #[test]
    fn one_that_does_not_answer_as_it_should_changes_nothing() {
        let place = Place::new("broken");
        let own = format!("echo desk-buddy {}", env!("CARGO_PKG_VERSION"));
        for does in [
            "exit 1",
            "echo desk-buddy 99.0.0; exit 1",
            "echo something else",
            "echo desk-buddy 99",
            "echo desk-buddy 0.9.0",
            &own,
        ] {
            assert!(put(&place.arrives(does), &place.program()).is_err(), "{does}");
        }
        let garbage = place.0.join("garbage");
        fs::write(&garbage, [0x7f, b'E', b'L', b'F', 9, 9]).unwrap();
        assert!(put(&garbage, &place.program()).is_err());
        assert!(put(&place.0.join("missing"), &place.program()).is_err());
        assert_eq!(place.read("desk-buddy").as_deref(), Some("the old one"));
        assert_eq!(leftovers(&place.program()).count(), 0);
    }

    #[test]
    fn leaves_alone_what_a_package_put_there_and_where_it_cannot_write() {
        let place = Place::new("whose");
        let mark = place.0.join("package");
        assert!(is_ours(&place.program(), &mark));
        fs::write(&mark, "deb").unwrap();
        assert!(is_ours(&place.program(), &mark), "it is not under /usr");
        assert!(!is_ours(Path::new("/usr/bin/desk-buddy"), &mark));
        assert!(!is_ours(Path::new("/no/such/folder/desk-buddy"), &mark));
        fs::set_permissions(&place.0, Permissions::from_mode(0o555)).unwrap();
        // Whoever administers the computer may write anywhere.
        if !rustix::process::getuid().is_root() {
            assert!(!is_ours(&place.program(), &mark));
        }
    }

    #[test]
    fn keeps_the_way_that_it_had_and_downloads_among_its_own_things() {
        assert_eq!(program(), std::env::current_exe().ok().as_deref());
        assert!(
            download_folder().ends_with("desk-buddy/updates") || download_folder().is_absolute()
        );
        let beside = beside(Path::new("/a/b/desk-buddy"), "old");
        assert_eq!(beside, Path::new("/a/b/.desk-buddy.old"));
    }
}
