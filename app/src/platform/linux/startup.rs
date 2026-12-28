//! Starting with the session, by the entry that desktops look for in ~/.config/autostart. Off is no file.

use super::{folders, install, processes, APP_ID};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Those that run what is in autostart by themselves, by their names in XDG_CURRENT_DESKTOP.
const DESKTOPS: &[&str] = &[
    "GNOME",
    "GNOME-Classic",
    "GNOME-Flashback",
    "Unity",
    "Budgie",
    "Pantheon",
    "KDE",
    "XFCE",
    "X-Cinnamon",
    "Cinnamon",
    "MATE",
    "LXQt",
    "LXDE",
    "COSMIC",
    "Deepin",
    "DDE",
    "UKUI",
    "Enlightenment",
];
/// What systemd does it with, for the window managers that ask it to.
const TARGET: &str = "xdg-desktop-autostart.target";
const PATIENCE: Duration = Duration::from_secs(2);
/// An entry is a few lines. Something this large is not one.
const LARGEST: u64 = 64 * 1024;

// ── The entry ────────────────────────────────────────────────────────────────

fn entry_in(config: &Path) -> PathBuf {
    config.join("autostart").join(format!("{APP_ID}.desktop"))
}

/// What a key of the entry says.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let lines = text.lines().map(str::trim);
    let own = lines.skip_while(|line| *line != "[Desktop Entry]").skip(1);
    own.take_while(|line| !line.starts_with('[')).find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim_end() == key).then(|| value.trim_start())
    })
}

/// Whether it says that you have turned it off.
fn is_off(text: &str) -> bool {
    value(text, "Hidden") == Some("true")
        || value(text, "X-GNOME-Autostart-enabled") == Some("false")
}

/// A program as it goes in Exec. It is quoted, with a backslash before what means something between quotes,
/// and then every backslash is doubled, as in every text of these files. A lone % would mean something else.
fn quoted(program: &str) -> String {
    let inside: String = program
        .chars()
        .flat_map(|it| [matches!(it, '"' | '`' | '$' | '\\').then_some('\\'), Some(it)])
        .flatten()
        .collect();
    format!("\"{}\"", inside.replace('\\', "\\\\").replace('%', "%%"))
}

/// Undoes what every text of these files does with backslashes.
fn unescaped(text: &str) -> String {
    let mut letters = text.chars();
    std::iter::from_fn(|| {
        let letter = letters.next()?;
        if letter != '\\' {
            return Some(letter);
        }
        Some(match letters.next()? {
            's' => ' ',
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            other => other,
        })
    })
    .collect()
}

/// The program that an Exec runs.
fn program_of(exec: &str) -> Option<PathBuf> {
    let line = unescaped(exec);
    let program = match line.strip_prefix('"') {
        Some(rest) => {
            let mut letters = rest.chars();
            let mut program = String::new();
            loop {
                match letters.next()? {
                    '"' => break program,
                    '\\' => program.push(letters.next()?),
                    other => program.push(other),
                }
            }
        }
        None => line.split(' ').next()?.to_string(),
    };
    Some(program.replace("%%", "%").into())
}

fn contents(program: &str) -> String {
    [
        "[Desktop Entry]",
        "Type=Application",
        "Name=Desk Buddy",
        "Comment=A pixel pet loose on your screen",
        &format!("Exec={} start", quoted(program)),
        &format!("Icon={APP_ID}"),
        "Terminal=false",
        "X-GNOME-Autostart-enabled=true",
        "",
    ]
    .join("\n")
}

fn read(entry: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(entry).ok()?.take(LARGEST).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Writes or removes the entry. It changes in one go: the desktop never sees half of it.
fn change(entry: &Path, program: &Path, is_on: bool) -> io::Result<()> {
    if !is_on {
        return match std::fs::remove_file(entry) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let program = program.to_str().filter(|it| !it.contains(['\n', '\r']));
    let program =
        program.ok_or_else(|| io::Error::other("the way to it cannot be written down"))?;
    if let Some(folder) = entry.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let part = entry.with_extension("part");
    std::fs::write(&part, contents(program))?;
    std::fs::rename(&part, entry)
}

/// Whether what it starts is no longer there. A bare name is looked for where programs are: it is not ours.
fn is_lost(text: &str) -> bool {
    value(text, "Exec")
        .and_then(program_of)
        .is_none_or(|program| program.is_absolute() && !program.exists())
}

fn own_entry() -> Option<String> {
    read(&entry_in(&folders::config_home()?))
}

// ── Window managers ──────────────────────────────────────────────────────────

fn runs_autostart(desktop: &str) -> bool {
    desktop.split(':').any(|name| DESKTOPS.iter().any(|it| it.eq_ignore_ascii_case(name)))
}

/// A way inside of a line of shell.
fn for_shell(program: &str) -> String {
    let is_plain = |it: char| it.is_ascii_alphanumeric() || "/._-+".contains(it);
    if program.chars().all(is_plain) {
        program.into()
    } else {
        format!("'{}'", program.replace('\'', r"'\''"))
    }
}

/// What the configuration of a window manager needs, and where it goes.
fn advice(desktop: &str, program: &str) -> Option<(&'static str, String)> {
    let start = format!("{} start", for_shell(program));
    let in_quotes = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let found = desktop.split(':').find_map(|name| {
        Some(match name.to_ascii_lowercase().as_str() {
            "hyprland" => (
                "~/.config/hypr/hyprland.lua",
                format!(
                    "hl.on(\"hyprland.start\", function() hl.exec_cmd(\"{}\") end)",
                    in_quotes(&start)
                ),
            ),
            "sway" => ("~/.config/sway/config", format!("exec {start}")),
            "i3" => ("~/.config/i3/config", format!("exec --no-startup-id {start}")),
            "niri" => (
                "~/.config/niri/config.kdl",
                format!("spawn-at-startup \"{}\" \"start\"", in_quotes(program)),
            ),
            "mango" => ("~/.config/mango/config.conf", format!("exec-once={start}")),
            "river" => {
                ("~/.config/river/init", format!("riverctl spawn \"{}\"", in_quotes(&start)))
            }
            "labwc" => ("~/.config/labwc/autostart", format!("{start} &")),
            "wayfire" => ("~/.config/wayfire.ini, under [autostart]", format!("buddy = {start}")),
            _ => return None,
        })
    });
    found
}

/// The entry is there, but not everybody looks at it. Their configuration is theirs: it only says what to
/// add to it.
fn advise(program: &Path) {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut ask = Command::new("systemctl");
    ask.args(["--user", "--quiet", "is-active", TARGET]);
    let is_run = runs_autostart(&desktop)
        || processes::run_briefly(&mut ask, PATIENCE).is_ok_and(|(is_up, _)| is_up);
    if is_run {
        return;
    }
    let program = program.to_string_lossy();
    crate::log(&match advice(&desktop, &program) {
        Some((file, line)) => {
            format!("{desktop} may not start it by itself: add this to {file}: {line}")
        }
        None => format!(
            "this desktop may not start it by itself: have it run `{} start` when it starts",
            for_shell(&program)
        ),
    });
}

// ── What the program asks ────────────────────────────────────────────────────

/// Whether it does: it has asked for it, and you have not turned it off outside of here.
pub fn starts_up() -> bool {
    own_entry().is_some_and(|text| !is_off(&text))
}

/// Whether you have turned it off in the settings of the desktop.
pub fn is_turned_off() -> bool {
    own_entry().is_some_and(|text| is_off(&text))
}

/// Runs at every start. If what the desktop starts is no longer there, it was this one before being moved.
/// And what is left of the version from before goes.
pub fn keep_up() {
    install::tidy_up();
    if own_entry().is_some_and(|text| !is_off(&text) && is_lost(&text)) {
        start_up(true);
    }
}

/// Starts with the session, or stops doing so. Says whether it could.
pub fn start_up(is_on: bool) -> bool {
    let (Some(config), Some(program)) = (folders::config_home(), install::program()) else {
        crate::log("starting with the session cannot be changed: something is not known");
        return false;
    };
    if let Err(error) = change(&entry_in(&config), program, is_on) {
        crate::log(&format!("starting with the session could not be changed: {error}"));
        return false;
    }
    if is_on {
        advise(program);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ways with everything that has to be written in some other way.
    const ODD: [&str; 6] = [
        "/usr/bin/desk-buddy",
        "/home/x/My Programs/desk-buddy",
        r#"/a "b" c/desk-buddy"#,
        r"/a\b/$HOME/`x`/desk-buddy",
        "/100%/desk-buddy",
        "/año/it's/desk-buddy",
    ];

    #[test]
    fn writes_the_way_to_the_program_as_the_standard_says_and_reads_it_back() {
        assert_eq!(quoted("/a b/x"), r#""/a b/x""#);
        assert_eq!(quoted(r"/a\b"), r#""/a\\\\b""#);
        assert_eq!(quoted("/$x"), r#""/\\$x""#);
        assert_eq!(quoted("/1%"), r#""/1%%""#);
        for way in ODD {
            let text = contents(way);
            let exec = value(&text, "Exec").unwrap();
            assert!(exec.ends_with("\" start"), "{exec}");
            assert_eq!(program_of(exec), Some(way.into()), "{exec}");
        }
        assert_eq!(program_of("/a/b start"), Some("/a/b".into()), "written by hand");
        assert_eq!(program_of(r"/a\sb"), Some("/a".into()));
        assert_eq!(program_of("\"/a"), None);
    }

    #[test]
    fn knows_when_you_have_turned_it_off_elsewhere() {
        let own = contents("/x");
        assert!(!is_off(&own));
        assert!(is_off(&own.replace("enabled=true", "enabled=false")));
        assert!(is_off(&format!("{own}Hidden=true\n")));
        assert!(is_off("[Desktop Entry]\n Hidden = true\n"));
        assert!(!is_off("[Desktop Entry]\nHidden=false\n[Desktop Action x]\nHidden=true\n"));
        assert!(!is_off("Hidden=true\n"));
    }

    #[test]
    fn on_is_a_file_and_off_is_none() {
        let folder = format!("desk-buddy-startup-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let entry = entry_in(&folder);
        assert!(entry.ends_with("autostart/io.github.itsdevmacb.DeskBuddy.desktop"));
        change(&entry, Path::new("/x/desk-buddy"), false).unwrap();
        change(&entry, Path::new("/x/desk-buddy"), true).unwrap();
        let text = read(&entry).unwrap();
        assert!(!is_off(&text) && is_lost(&text), "there is nothing at /x");
        std::fs::write(&entry, format!("{text}Hidden=true\n")).unwrap();
        let own = std::env::current_exe().unwrap();
        change(&entry, &own, true).unwrap();
        let text = read(&entry).unwrap();
        assert!(!is_off(&text) && !is_lost(&text), "what you say here goes before");
        assert!(change(&entry, Path::new("/a\nb"), true).is_err());
        change(&entry, &own, false).unwrap();
        assert!(!entry.exists());
        assert_eq!(std::fs::read_dir(folder.join("autostart")).unwrap().count(), 0);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_a_program_that_is_gone_is_lost() {
        assert!(is_lost("[Desktop Entry]\nExec=/no/such/desk-buddy start\n"));
        assert!(is_lost("[Desktop Entry]\nName=Desk Buddy\n"));
        assert!(!is_lost("[Desktop Entry]\nExec=desk-buddy start\n"));
        assert!(!is_lost("[Desktop Entry]\nExec=\"/bin/sh\" start\n"));
    }

    #[test]
    fn desktops_start_it_and_window_managers_are_told_how_to() {
        assert!(runs_autostart("ubuntu:GNOME") && runs_autostart("KDE"));
        for manager in ["Hyprland", "sway", "i3", "niri", "mango", "river", "labwc:wlroots"] {
            assert!(!runs_autostart(manager), "{manager}");
            let (_, line) = advice(manager, "/a b/desk-buddy").expect(manager);
            assert!(line.contains("/a b/desk-buddy") && line.contains("start"), "{line}");
        }
        assert_eq!(advice("sway", "/x/desk-buddy").unwrap().1, "exec /x/desk-buddy start");
        assert_eq!(for_shell("/it's"), r"'/it'\''s'");
        assert!(advice("", "/x").is_none() && advice("dwm", "/x").is_none());
    }
}
