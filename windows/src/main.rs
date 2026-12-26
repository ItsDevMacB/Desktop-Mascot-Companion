//! Desk Buddy for Windows 11. One thread and one loop: Windows leaves its messages in a queue, and the
//! loop lets the pet live, looks around and answers to them. Between one thing and the next, it sleeps.
#![windows_subsystem = "windows"]

mod app;
mod config;
mod panel;
mod screen;
mod script;
mod senses;
mod shell;
mod text;

use std::io::Write;
use std::path::Path;

/// Leaves a note in %APPDATA%\DeskBuddy\log.txt, which never grows beyond a few pages.
pub fn log(text: &str) {
    const ENOUGH: u64 = 64 * 1024;
    let Some(folder) = std::env::var_os("APPDATA").map(|home| Path::new(&home).join("DeskBuddy")) else { return };
    let path = folder.join("log.txt");
    if std::fs::metadata(&path).is_ok_and(|it| it.len() > ENOUGH) {
        let _ = std::fs::remove_file(&path);
    }
    let _ = std::fs::create_dir_all(&folder);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{text}");
    }
}

pub fn save_bmp(picture: &mut screen::Picture, path: &Path) -> std::io::Result<()> {
    let (width, height) = (picture.width, picture.height);
    let size = (width * height * 4) as u32;
    let mut bytes = b"BM".to_vec();
    for number in [54 + size, 0, 54, 40, width as u32, (-height) as u32, 1 | 32 << 16, 0, size, 0, 0, 0, 0] {
        bytes.extend(number.to_le_bytes());
    }
    picture.pixels().iter().for_each(|pixel| bytes.extend((pixel | 0xFF00_0000).to_le_bytes()));
    std::fs::write(path, bytes)
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match words.first().map(String::as_str) {
        Some("selftest") => app::selftest(Path::new(words.get(1).map_or(".", String::as_str))),
        // One is enough: a second one only passes on what it was told.
        _ if shell::tell_running(&words.join(" ")) => Ok(()),
        _ => app::run(&words.join(" ")),
    };
    if let Err(error) = outcome {
        log(&format!("stopped: {error}"));
        std::process::exit(1);
    }
}
