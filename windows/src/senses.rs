//! What the pet notices of the computer: typing, music and videos, whether you are away, how busy the
//! processor is, the battery and what Claude Code is up to.

use serde_json::Value;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Media::MediaPlaybackType;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK,
    RIDEV_REMOVE, RID_INPUT,
};

// ── Keyboard: how many presses wrote something, never which ones ─────────────

const RELEASED: u16 = 1;
const EXTENDED: u16 = 2;

/// Tells writing from shortcuts. The only keys it remembers are the ones being held right now.
#[derive(Default)]
struct Keys {
    ctrl: bool,
    alt: bool,
    alt_gr: bool,
    win: bool,
    held: u16,
    count: u32,
}

impl Keys {
    fn hear(&mut self, key: u16, flags: u16) {
        let is_down = flags & RELEASED == 0;
        match key {
            0x11 => self.ctrl = is_down,
            0x12 if flags & EXTENDED != 0 => self.alt_gr = is_down,
            0x12 => self.alt = is_down,
            0x5B | 0x5C => self.win = is_down,
            _ if !is_down => {
                if self.held == key {
                    self.held = 0;
                }
            }
            // The same key again without letting go: it is only repeating.
            _ if self.held == key => {}
            _ => {
                self.held = key;
                let is_shortcut = self.win || self.alt || (self.ctrl && !self.alt_gr);
                if !is_shortcut && writes(key) {
                    self.count += 1;
                }
            }
        }
    }
}

/// Letters, digits, signs, space, Enter and Backspace.
fn writes(key: u16) -> bool {
    matches!(key, 0x08 | 0x0D | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

thread_local! {
    static KEYS: RefCell<Keys> = RefCell::default();
}

/// Starts or stops hearing the keyboard. Windows sends the presses to `window` as WM_INPUT; there is no
/// hook, so nothing here can slow down or alter what you type.
pub fn listen_to_keys(window: HWND, is_on: bool) {
    KEYS.with_borrow_mut(|keys| *keys = Keys::default());
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: if is_on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if is_on { window } else { HWND::default() },
    };
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    if let Err(error) = unsafe { RegisterRawInputDevices(&[device], size) } {
        if is_on {
            crate::log(&format!("cannot hear the keyboard: {error}"));
        }
    }
}

/// Takes the news of a WM_INPUT.
pub fn hear_key(handle: isize) {
    let mut input = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let got = unsafe {
        GetRawInputData(HRAWINPUT(handle as _), RID_INPUT, Some(&mut input as *mut _ as _), &mut size, header)
    };
    // 1: a keyboard.
    if got != u32::MAX && input.header.dwType == 1 {
        let key = unsafe { input.data.keyboard };
        KEYS.with_borrow_mut(|keys| keys.hear(key.VKey, key.Flags));
    }
}

pub fn has_keys() -> bool {
    KEYS.with_borrow(|keys| keys.count > 0)
}

pub fn take_keys() -> u32 {
    KEYS.with_borrow_mut(|keys| std::mem::take(&mut keys.count))
}

// ── The computer ─────────────────────────────────────────────────────────────

pub fn idle() -> Duration {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let now = unsafe { GetTickCount() };
    let known = unsafe { GetLastInputInfo(&mut info) }.as_bool();
    Duration::from_millis(if known { now.wrapping_sub(info.dwTime) as u64 } else { 0 })
}

fn ticks(time: FILETIME) -> u64 {
    (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
}

/// How busy the processor has been since the last time, from 0 to 1.
#[derive(Default)]
pub struct Processor {
    idle: u64,
    total: u64,
}

impl Processor {
    pub fn load(&mut self) -> f64 {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        // The kernel time counts the idle one in.
        let (idle, total) = (ticks(idle), ticks(kernel) + ticks(user));
        let (rested, passed) = (idle - self.idle, total - self.total);
        let is_first = self.total == 0;
        (self.idle, self.total) = (idle, total);
        if is_first || passed == 0 { 0.0 } else { 1.0 - rested as f64 / passed as f64 }
    }
}

/// (is running out, is on battery), or None without one.
pub fn battery() -> Option<(bool, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    // 128: no battery. 255: unknown.
    if status.BatteryFlag >= 128 || status.BatteryLifePercent > 100 {
        return None;
    }
    let drains = status.ACLineStatus == 0;
    Some((drains && status.BatteryLifePercent <= 15, drains))
}

// ── Music and videos ─────────────────────────────────────────────────────────

const VIDEO_PLAYERS: &[&str] =
    &["vlc", "mpv", "mpc-hc", "mpc-be", "potplayer", "kodi", "plex", "stremio", "jellyfin", "netflix", "disney", "primevideo", "movies"];
const BROWSERS: &[&str] =
    &["firefox", "308046b0af4a39cb", "chrome", "brave", "vivaldi", "opera", "msedge", "zen", "librewolf", "thorium", "arc"];
const SONG_HINTS: &[&str] = &[
    "official audio", "official video", "official music video", "music video", "video oficial", "audio oficial",
    "videoclip", "lyric", "visualizer", "full album", "playlist", "lo-fi", "lofi",
];

pub struct Playing {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_video: bool,
    pub is_music: bool,
}

/// "music" or "video". The same criteria as lib/media.luau, less the address, which Windows does not tell.
pub fn kind_of(it: &Playing) -> &'static str {
    let mentions = |text: &str, words: &[&str]| {
        let text = text.to_lowercase();
        words.iter().any(|word| text.contains(word))
    };
    let is_song = !it.album.is_empty()
        || mentions(&it.artist, &["vevo", " - topic"])
        || mentions(&it.title, SONG_HINTS)
        || mentions(&it.app, &["music"]);
    if is_song {
        "music"
    } else if mentions(&it.app, VIDEO_PLAYERS) || it.is_video || (mentions(&it.app, BROWSERS) && !it.is_music) {
        "video"
    } else {
        "music"
    }
}

fn whats_playing(sessions: &Sessions) -> windows::core::Result<Option<Playing>> {
    for session in sessions.GetSessions()? {
        let info = session.GetPlaybackInfo()?;
        if info.PlaybackStatus()? != Playback::Playing {
            continue;
        }
        let kind = info.PlaybackType().and_then(|kind| kind.Value()).unwrap_or(MediaPlaybackType::Unknown);
        let about = session.TryGetMediaPropertiesAsync()?.join()?;
        return Ok(Some(Playing {
            app: session.SourceAppUserModelId()?.to_string(),
            title: about.Title()?.to_string(),
            artist: about.Artist()?.to_string(),
            album: about.AlbumTitle()?.to_string(),
            is_video: kind == MediaPlaybackType::Video,
            is_music: kind == MediaPlaybackType::Music,
        }));
    }
    Ok(None)
}

/// Looks at what is playing every couple of seconds, on a thread of its own: players may take their time
/// to answer. Tells only when it changes: (kind, title).
pub fn watch_media(tell: impl Fn(Option<(&'static str, String)>) + Send + 'static) {
    let watch = move || {
        let sessions = match Sessions::RequestAsync().and_then(|asked| asked.join()) {
            Ok(sessions) => sessions,
            Err(error) => return crate::log(&format!("cannot tell what is playing: {error}")),
        };
        let mut last = None;
        loop {
            let playing = whats_playing(&sessions).unwrap_or(None);
            let news = playing.map(|it| (kind_of(&it), it.title.chars().take(80).collect::<String>()));
            if news != last {
                tell(news.clone());
                last = news;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    };
    let started = std::thread::Builder::new().name("media".into()).stack_size(256 * 1024).spawn(watch);
    if let Err(error) = started {
        crate::log(&format!("cannot tell what is playing: {error}"));
    }
}

// ── Claude Code ──────────────────────────────────────────────────────────────

/// Work shorter than this is not worth a celebration.
const WORTH_IT: Duration = Duration::from_secs(10);

pub struct News {
    pub state: &'static str,
    pub seconds: Option<u64>,
}

/// Sums up all the sessions and says when something changes, like lib/sessions.luau.
pub struct Claude {
    folder: PathBuf,
    current: &'static str,
    since: Instant,
    count: usize,
}

fn state_of(text: &str) -> Option<&'static str> {
    let session: Value = serde_json::from_str(text).ok()?;
    match session["status"].as_str()? {
        "busy" => Some("working"),
        "waiting" => Some("waiting"),
        "idle" | "shell" => Some("idle"),
        _ => None,
    }
}

/// Whether the process that wrote a file is still there. Numbers get reused, so one that started after
/// the file was last written is some other process.
fn is_alive(pid: u32, written: std::time::SystemTime) -> bool {
    const STILL_ACTIVE: u32 = 259;
    // From 1601, where Windows starts counting, to 1970.
    const TO_1970: Duration = Duration::from_secs(11_644_473_600);
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let (mut born, mut code) = (FILETIME::default(), 0);
    let mut unused = [FILETIME::default(); 3];
    let [ended, kernel, user] = &mut unused;
    let known = unsafe {
        let known = GetExitCodeProcess(process, &mut code).is_ok()
            && GetProcessTimes(process, &mut born, ended, kernel, user).is_ok();
        let _ = CloseHandle(process);
        known
    };
    let born = Duration::from_nanos(ticks(born).saturating_mul(100).min(u64::MAX)).checked_sub(TO_1970);
    let written = written.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    known && code == STILL_ACTIVE && born.is_none_or(|born| born <= written + Duration::from_secs(2))
}

impl Claude {
    pub fn new() -> Self {
        let home = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude")
        });
        Self { folder: home.join("sessions"), current: "idle", since: Instant::now(), count: 0 }
    }

    pub fn state(&self) -> &'static str {
        self.current
    }

    pub fn forget(&mut self) {
        (self.current, self.count) = ("idle", 0);
    }

    /// Reads only `<pid>.json` files, and of each one only the status.
    pub fn look(&mut self) -> Option<News> {
        let files = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let states = files.filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let pid = name.strip_suffix(".json")?.parse().ok()?;
            let state = state_of(&std::fs::read_to_string(file.path()).ok()?)?;
            is_alive(pid, file.metadata().ok()?.modified().ok()?).then_some(state)
        });
        let states: Vec<_> = states.collect();
        self.sum_up(&states, Instant::now())
    }

    fn sum_up(&mut self, states: &[&'static str], now: Instant) -> Option<News> {
        let state = ["waiting", "working"].into_iter().find(|state| states.contains(state)).unwrap_or("idle");
        let was_closed = states.len() < self.count;
        self.count = states.len();
        let before = std::mem::replace(&mut self.current, state);
        if state == before {
            return None;
        }
        if state != "idle" {
            // Stopping to ask is part of the same job.
            if before == "idle" {
                self.since = now;
            }
            return Some(News { state, seconds: None });
        }
        let took = now - self.since;
        if was_closed || took < WORTH_IT {
            return Some(News { state: "idle", seconds: None });
        }
        Some(News { state: "done", seconds: Some(took.as_secs_f64().round() as u64) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(presses: &[(u16, u16)]) -> u32 {
        let mut keys = Keys::default();
        for (key, flags) in presses {
            keys.hear(*key, *flags);
        }
        keys.count
    }

    #[test]
    fn writing_counts_and_shortcuts_do_not() {
        assert_eq!(typed(&[(0x41, 0), (0x41, 1), (0x42, 0), (0x42, 1)]), 2);
        assert_eq!(typed(&[(0x11, 0), (0x31, 0), (0x31, 1), (0x11, 1)]), 0, "Ctrl+1");
        assert_eq!(typed(&[(0x12, 0), (0x41, 0)]), 0, "Alt+A");
        assert_eq!(typed(&[(0x5B, 0), (0x41, 0)]), 0, "Win+A");
        assert_eq!(typed(&[(0x25, 0), (0x74, 0)]), 0, "an arrow and F5");
    }

    #[test]
    fn alt_gr_writes_though_windows_calls_it_ctrl_alt() {
        assert_eq!(typed(&[(0x11, 0), (0x12, EXTENDED), (0x51, 0)]), 1);
    }

    #[test]
    fn a_key_held_down_counts_once() {
        assert_eq!(typed(&[(0x41, 0), (0x41, 0), (0x41, 0), (0x41, 1), (0x41, 0)]), 2);
    }

    #[test]
    fn a_long_job_ends_in_a_celebration_and_a_short_one_does_not() {
        let start = Instant::now();
        let mut claude = Claude::new();
        assert_eq!(claude.sum_up(&["working"], start).unwrap().state, "working");
        assert_eq!(claude.sum_up(&["waiting"], start + Duration::from_secs(8)).unwrap().state, "waiting");
        assert!(claude.sum_up(&["waiting"], start + Duration::from_secs(9)).is_none());
        let news = claude.sum_up(&["idle"], start + Duration::from_secs(20)).unwrap();
        assert_eq!((news.state, news.seconds), ("done", Some(20)));
        claude.sum_up(&["working"], start + Duration::from_secs(30));
        assert_eq!(claude.sum_up(&["idle"], start + Duration::from_secs(33)).unwrap().state, "idle");
        claude.sum_up(&["working"], start + Duration::from_secs(40));
        assert_eq!(claude.sum_up(&[], start + Duration::from_secs(90)).unwrap().state, "idle", "closed half way");
    }

    #[test]
    fn this_process_is_alive() {
        assert!(is_alive(std::process::id(), std::time::SystemTime::now()));
        assert!(!is_alive(std::process::id(), std::time::UNIX_EPOCH), "it started after the file was written");
    }

    #[test]
    fn songs_are_told_from_videos() {
        let it = |app: &str, title: &str, album: &str, is_video| Playing {
            app: app.into(), title: title.into(), artist: "x".into(), album: album.into(), is_video, is_music: false,
        };
        assert_eq!(kind_of(&it("Spotify.exe", "a", "b", false)), "music");
        assert_eq!(kind_of(&it("chrome.exe", "How to cook", "", false)), "video");
        assert_eq!(kind_of(&it("chrome.exe", "Song (Official Video)", "", true)), "music");
        assert_eq!(kind_of(&it("vlc.exe", "film", "", false)), "video");
    }
}
