//! The fonts of the system, for the letters that ours do not have: titles of songs come in any script. Which
//! one, fontconfig says, once for each script, and only then is its file read.

use ab_glyph::{Font as _, FontArc, FontVec, GlyphId};
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long fontconfig gets to answer: the menu waits for it.
const PATIENCE: Duration = Duration::from_millis(400);
/// How often it is asked whether it is done.
const NAP: Duration = Duration::from_millis(2);
/// No font is larger: the largest ones, with all of Chinese, Japanese and Korean, are some 30 MB.
const LARGEST_FILE: u64 = 64 << 20;
/// What fontconfig says is a path and a number.
const LONGEST_ANSWER: u64 = 8 << 10;
/// Enough for the titles of an evening, and a bound to what strange ones can cost.
const MOST_QUESTIONS: usize = 24;

/// Stretches of characters that a font usually has all of or none of.
#[rustfmt::skip]
const SCRIPTS: &[(u32, u32)] = &[
    (0x0370, 0x03FF), (0x0400, 0x052F), (0x0530, 0x058F), (0x0590, 0x05FF), (0x0600, 0x06FF),
    (0x0900, 0x097F), (0x0980, 0x09FF), (0x0A00, 0x0A7F), (0x0A80, 0x0AFF), (0x0B00, 0x0B7F),
    (0x0B80, 0x0BFF), (0x0C00, 0x0C7F), (0x0C80, 0x0CFF), (0x0D00, 0x0D7F), (0x0D80, 0x0DFF),
    (0x0E00, 0x0E7F), (0x0E80, 0x0EFF), (0x0F00, 0x0FFF), (0x1000, 0x109F), (0x10A0, 0x10FF),
    (0x1200, 0x139F), (0x1780, 0x17FF), (0x3040, 0x30FF), (0x3400, 0x9FFF), (0xAC00, 0xD7AF),
    (0x1F300, 0x1FAFF),
];

/// Where the stretch of a character starts. What is in none of those goes by blocks of 256.
fn script_of(it: char) -> u32 {
    let code = u32::from(it);
    let listed = SCRIPTS.iter().find(|(first, last)| (*first..=*last).contains(&code));
    listed.map_or(code & !0xFF, |(first, _)| *first)
}

#[derive(Default)]
pub struct Others {
    /// The scripts that have been asked about, whether or not there is a font for them.
    asked: HashSet<u32>,
}

impl Others {
    /// The first of `faces` from `first` on that has it, after asking for one that does if it is the first
    /// time for its script.
    pub fn find(
        &mut self,
        faces: &mut Vec<FontArc>,
        first: usize,
        it: char,
    ) -> Option<(usize, GlyphId)> {
        let has = |faces: &[FontArc]| {
            let ids = faces.iter().enumerate().skip(first).map(|(i, face)| (i, face.glyph_id(it)));
            ids.into_iter().find(|(_, id)| id.0 != 0)
        };
        if let Some(found) = has(faces) {
            return Some(found);
        }
        if self.asked.len() >= MOST_QUESTIONS || !self.asked.insert(script_of(it)) {
            return None;
        }
        match ask(it).and_then(|(path, index)| load(Path::new(&path), index)) {
            Ok(face) => faces.push(face),
            Err(error) => crate::log(&format!("no font for some letters: {error}")),
        }
        has(faces)
    }
}

/// Which file, and which font inside of it, fontconfig would use for a character.
fn ask(it: char) -> Result<(String, u32), String> {
    let pattern = format!(":charset={:x}:color=false", u32::from(it));
    let mut command = Command::new("fc-match");
    command.args(["-f", "%{file}\n%{index}", &pattern]);
    read_answer(&answer_of(command)?)
}

fn answer_of(mut command: Command) -> Result<String, String> {
    let say = |error: std::io::Error| format!("fc-match: {error}");
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(say)?;
    let end = Instant::now() + PATIENCE;
    // What it says is far shorter than what a pipe holds, so it never waits for it to be read.
    while child.try_wait().map_err(say)?.is_none() {
        if Instant::now() >= end {
            // Nothing else can be done about one that will not die, so it is left behind.
            let _ = child.kill().and_then(|()| child.wait().map(drop));
            return Err("fc-match takes too long".into());
        }
        std::thread::sleep(NAP);
    }
    let mut answer = String::new();
    let out = child.stdout.take().ok_or("fc-match says nothing")?;
    out.take(LONGEST_ANSWER).read_to_string(&mut answer).map_err(say)?;
    Ok(answer)
}

fn read_answer(answer: &str) -> Result<(String, u32), String> {
    let (path, index) = answer.split_once('\n').ok_or("fc-match says nothing")?;
    let index: u32 = index.trim().parse().map_err(|_| "fc-match gives no number")?;
    if !Path::new(path).is_absolute() {
        return Err("fc-match gives no file".into());
    }
    // In a variable font the upper half of the number says which of its styles: the first one will do.
    Ok((path.into(), index & 0xFFFF))
}

/// The file is data from outside: of a sensible size, and a font with sensible measures. It is read and not
/// mapped, so that it cannot change under our feet.
fn load(path: &Path, index: u32) -> Result<FontArc, String> {
    let say = |error: std::io::Error| format!("{}: {error}", path.display());
    let about = std::fs::metadata(path).map_err(say)?;
    if !about.is_file() || about.len() > LARGEST_FILE {
        return Err(format!("{} is not a font to read", path.display()));
    }
    let mut data = Vec::new();
    let file = std::fs::File::open(path).map_err(say)?;
    file.take(LARGEST_FILE).read_to_end(&mut data).map_err(say)?;
    let font = FontVec::try_from_vec_and_index(data, index)
        .map_err(|_| format!("{} is not a font", path.display()))?;
    let is_sane = font.units_per_em().is_some_and(|it| it >= 16.0) && font.height_unscaled() > 0.0;
    if !is_sane {
        return Err(format!("{} has impossible measures", path.display()));
    }
    Ok(FontArc::new(font))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTER: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");

    /// A file of its own for one test, gone when the test is over.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn with(name: &str, data: &[u8]) -> Self {
            let name = format!("desk-buddy-{}-{name}", std::process::id());
            let path = std::env::temp_dir().join(name);
            std::fs::write(&path, data).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn a_script_is_asked_about_once_whichever_letter_of_it() {
        assert_eq!(script_of('α'), script_of('Ω'));
        assert_eq!(script_of('漢'), script_of('字'));
        assert_ne!(script_of('α'), script_of('я'));
        assert_eq!(script_of('♪'), script_of('♫'));
    }

    #[test]
    fn takes_apart_what_fontconfig_says() {
        assert_eq!(read_answer("/f/a.ttc\n2"), Ok(("/f/a.ttc".into(), 2)));
        assert_eq!(read_answer("/f/v.ttf\n196608\n"), Ok(("/f/v.ttf".into(), 0)));
        for nonsense in ["", "/f/a.ttf", "a.ttf\n0", "/f/a.ttf\nsoon"] {
            assert!(read_answer(nonsense).is_err(), "{nonsense:?}");
        }
    }

    #[test]
    fn gives_up_on_a_command_that_does_not_answer() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let before = Instant::now();
        assert!(answer_of(command).is_err());
        assert!(before.elapsed() < Duration::from_secs(5));
        assert!(answer_of(Command::new("/there/is/no/such/thing")).is_err());
    }

    #[test]
    fn a_bad_file_is_no_font_and_breaks_nothing() {
        let junk = Scratch::with("junk", &[0xA5; 4096]);
        let half = Scratch::with("half", &INTER[..INTER.len() / 3]);
        assert!(load(&junk.0, 0).is_err());
        assert!(load(Path::new("/dev/zero"), 0).is_err());
        assert!(load(Path::new("/there/is/no/font"), 0).is_err());
        // Cut short, it may still open: then whatever it has can be asked for.
        for path in [&half.0, &junk.0] {
            if let Ok(font) = load(path, 7) {
                assert!(font.outline(font.glyph_id('a')).is_some());
            }
        }
    }

    #[test]
    fn a_font_with_broken_insides_breaks_nothing() {
        // Past the list of its tables, every so many bytes one is turned over.
        for step in [7, 31, 101, 977] {
            let mut data = INTER.to_vec();
            data.iter_mut().skip(300).step_by(step).for_each(|byte| *byte ^= 0xFF);
            let broken = Scratch::with(&format!("broken{step}"), &data);
            let Ok(font) = load(&broken.0, 0) else { continue };
            for it in (' '..='ſ').map(|it| font.glyph_id(it)) {
                let _ = (font.h_advance_unscaled(it), font.outline(it));
            }
        }
    }
}
