//! What is playing. Most players tell Windows. Browsers do too, but they call everything music, and it
//! is the title of their window that says which page it is. And a few players tell nothing at all: those
//! are found by the sound they make.

use crate::others::{has_inside, process_of, program_of, windows_in_sight, Window};
use std::time::{Duration, Instant};
use windows::core::{Error, Interface, Result, RuntimeType};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackType;
use windows::Win32::Foundation::ERROR_TIMEOUT;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows_future::{AsyncStatus, IAsyncOperation};

const EVERY: Duration = Duration::from_secs(2);
/// The longest title, in characters.
const LONGEST: usize = 300;
/// How long anybody gets to answer.
const PATIENCE: Duration = Duration::from_secs(2);

/// What is known of what is playing. Telling music from video is up to lib/media.luau.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Playing {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The address of the page, as far as its window lets know.
    pub url: String,
    /// "music" or "video", when it is known for sure.
    pub kind: Option<&'static str>,
}

// ── The page a browser is on ─────────────────────────────────────────────────

/// Chromium and all that come from it, and Firefox and its own.
const BROWSER_WINDOWS: &[&str] = &["Chrome_WidgetWin_1", "MozillaWindowClass"];

/// What the window of a page says, and the address that goes with it. The first one that is there wins.
const PAGES: &[(&str, &str)] = &[
    ("youtube music", "https://music.youtube.com/"),
    ("youtube", "https://www.youtube.com/"),
    ("spotify", "https://open.spotify.com/"),
    ("soundcloud", "https://soundcloud.com/"),
    ("deezer", "https://www.deezer.com/"),
    ("tidal", "https://tidal.com/"),
    ("bandcamp", "https://bandcamp.com/"),
    ("apple music", "https://music.apple.com/"),
    ("amazon music", "https://music.amazon.com/"),
    ("mixcloud", "https://www.mixcloud.com/"),
    ("audiomack", "https://audiomack.com/"),
    ("pandora", "https://www.pandora.com/"),
    ("qobuz", "https://play.qobuz.com/"),
    ("tunein", "https://tunein.com/"),
    ("iheart", "https://www.iheart.com/"),
    ("netflix", "https://www.netflix.com/"),
    ("twitch", "https://www.twitch.tv/"),
];

/// Lower case and with single spaces, which is how two titles can be compared.
fn plain(text: &str) -> String {
    text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a window says after `title`, if it has it as whole words: there are songs called "One", and plenty
/// of windows about a phone.
fn after<'a>(window: &'a str, title: &str) -> Option<&'a str> {
    let is_in_a_word = |beside: Option<char>| beside.is_some_and(char::is_alphanumeric);
    window.match_indices(title).find_map(|(at, _)| {
        let (before, rest) = (&window[..at], &window[at + title.len()..]);
        (!is_in_a_word(before.chars().next_back()) && !is_in_a_word(rest.chars().next()))
            .then_some(rest)
    })
}

/// The address of the page that is playing `title`, if `window` is the title of its window:
/// "Title - YouTube - Google Chrome". Empty if it is, but the page is none of the known ones.
fn address_in(window: &str, title: &str, artist: &str) -> Option<&'static str> {
    let (window, title, artist) = (plain(window), plain(title), plain(artist));
    if title.is_empty() {
        return None;
    }
    let rest = after(&window, &title)?;
    let page = |is_it: &dyn Fn(&str) -> bool| {
        PAGES.iter().find(|(name, _)| is_it(name)).map(|(_, address)| *address)
    };
    let last = title.rsplit(['|', '-', '–', '—', '•']).next().unwrap_or_default().trim_start();
    let address = page(&|name| rest.contains(name))
        // Without a title of its own, a page plays under the whole title of its tab: "Film | Netflix".
        .or_else(|| page(&|name| last.starts_with(name)))
        // Spotify names the artist instead of itself: "Song • Artist".
        .or_else(|| {
            (!artist.is_empty() && rest.contains(&artist)).then_some("https://open.spotify.com/")
        });
    Some(address.unwrap_or_default())
}

fn address_of(it: &Playing, windows: &[Window]) -> Option<&'static str> {
    windows
        .iter()
        .filter(|window| BROWSER_WINDOWS.contains(&window.class.as_str()))
        .find_map(|window| address_in(&window.title, &it.title, &it.artist))
}

/// The page each browser was on the last time that its tab was in front: the browser and the address.
#[derive(Default)]
struct Page {
    app: String,
    url: String,
}

impl Page {
    /// Where it is playing. Behind another tab it cannot be seen, but it is still the page that it was.
    fn url_for(&mut self, it: &Playing, seen: Option<&'static str>) -> String {
        if let Some(url) = seen {
            *self = Self { app: it.app.clone(), url: url.into() };
        }
        if self.app == it.app && !self.url.is_empty() {
            return self.url.clone();
        }
        // Without an artist, Chrome puts the address of the page in its place: "vimeo.com".
        let is_address = it.artist.contains('.') && !it.artist.contains(char::is_whitespace);
        if is_address {
            it.artist.clone()
        } else {
            String::new()
        }
    }
}

// ── Players that tell Windows ────────────────────────────────────────────────

/// Players of films that also say when it is a song. Not so browsers: to them everything is music.
const TRUSTED: &[&str] = &["mpv", "vlc", "mpc-", "kodi", "xbmc", "potplayer", "plex", "smplayer"];

/// Those of the store have the name of the maker before their own: "VideoLAN.VLC_…".
fn is_trusted(app: &str) -> bool {
    let app = app.to_lowercase();
    TRUSTED.iter().any(|name| app.contains(name))
}

/// Firefox goes by a number, which comes from the folder it is in.
fn name_of(app: String) -> String {
    if app.len() == 16 && app.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        "firefox".into()
    } else {
        app
    }
}

/// Waits for an answer, but not forever: a player that has hung would keep the others from being noticed.
fn answer<T: RuntimeType + 'static>(asked: IAsyncOperation<T>) -> Result<T> {
    let since = Instant::now();
    while asked.Status()? == AsyncStatus::Started {
        if since.elapsed() > PATIENCE {
            let _ = asked.Cancel();
            return Err(Error::from(ERROR_TIMEOUT));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    asked.GetResults()
}

/// What a page says of itself goes all the way to the menu, and it may be as long as it wants.
fn short(text: &str) -> String {
    text.chars().take(LONGEST).collect()
}

fn describe(session: &Session) -> Result<Playing> {
    let about = answer(session.TryGetMediaPropertiesAsync()?)?;
    let app = name_of(session.SourceAppUserModelId()?.to_string());
    let says =
        about.PlaybackType().and_then(|kind| kind.Value()).unwrap_or(MediaPlaybackType::Unknown);
    let is_trusted = is_trusted(&app);
    let kind = match says {
        MediaPlaybackType::Video => Some("video"),
        MediaPlaybackType::Music if is_trusted => Some("music"),
        _ => None,
    };
    Ok(Playing {
        app,
        title: short(&about.Title()?.to_string()),
        artist: short(&about.Artist()?.to_string()),
        album: short(&about.AlbumTitle()?.to_string()),
        url: String::new(),
        kind,
    })
}

/// The one that is playing: the one that the keys of the keyboard would stop, or else any other. One that
/// does not answer does not hide the rest.
fn told(sessions: &Sessions) -> Result<Option<Playing>> {
    let is_playing = |session: &Session| {
        session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|status| status == Status::Playing)
    };
    let about = |session: Session| {
        let told = describe(&session);
        told.inspect_err(|error| {
            crate::log(&format!("a player does not say what it plays: {error}"))
        })
    };
    let all = sessions.GetCurrentSession().into_iter().chain(sessions.GetSessions()?);
    Ok(all.filter(is_playing).find_map(|session| about(session).ok()))
}

/// Asks Windows. `kept` is who answers; without one, or if it fails, another is asked for: right after
/// signing in there may be nobody yet.
fn ask(kept: &mut Option<Sessions>) -> Result<Option<Playing>> {
    let sessions = match kept.take() {
        Some(sessions) => sessions,
        None => answer(Sessions::RequestAsync()?)?,
    };
    let playing = told(&sessions)?;
    *kept = Some(sessions);
    Ok(playing)
}

// ── Players that do not ──────────────────────────────────────────────────────

/// Their programs and what they play. For the ones that play both it depends.
const QUIET_PLAYERS: &[(&str, Option<&str>)] = &[
    ("vlc.exe", None),
    ("winamp.exe", Some("music")),
    ("musicbee.exe", Some("music")),
    ("aimp.exe", Some("music")),
    ("itunes.exe", Some("music")),
    ("wmplayer.exe", None),
    ("mpc-hc64.exe", Some("video")),
    ("mpc-hc.exe", Some("video")),
    ("mpc-be64.exe", Some("video")),
    ("mpc-be.exe", Some("video")),
    ("potplayermini64.exe", Some("video")),
    ("potplayermini.exe", Some("video")),
    ("kmplayer64.exe", Some("video")),
    ("kmplayer.exe", Some("video")),
    ("gom64.exe", Some("video")),
    ("gom.exe", Some("video")),
    ("smplayer.exe", Some("video")),
];

/// The processes that are making a sound right now.
fn sounding() -> Result<Vec<u32>> {
    // SAFETY: plain COM calls. The media thread has COM started for as long as it lives.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut processes = Vec::new();
        for i in 0..list.GetCount()? {
            let session = list.GetSession(i)?;
            if session.GetState()? == AudioSessionStateActive {
                processes.push(session.cast::<IAudioSessionControl2>()?.GetProcessId()?);
            }
        }
        Ok(processes)
    }
}

/// "Song - VLC media player" without the player. Its name changes with the language. Nothing from the
/// other windows that a player may have.
fn song_in(title: &str) -> &str {
    title.rsplit_once(" - ").map_or("", |(song, _)| song)
}

fn found(windows: &[Window]) -> Option<Playing> {
    let players = windows.iter().filter_map(|window| {
        let process = process_of(window.handle);
        let program = program_of(process)?.file_name()?.to_string_lossy().to_lowercase();
        let (name, kind) = QUIET_PLAYERS.iter().find(|(name, _)| *name == program)?;
        Some((window, process, *name, *kind))
    });
    let players: Vec<_> = players.collect();
    if players.is_empty() {
        // Nobody to listen to: the sound is left alone.
        return None;
    }
    let processes = sounding().unwrap_or_else(|error| {
        crate::log(&format!("cannot tell who is making a sound: {error}"));
        Vec::new()
    });
    let mut heard =
        players.iter().filter(|(_, process, ..)| processes.contains(process)).peekable();
    let (_, _, name, kind) = **heard.peek()?;
    let shows_film = || {
        name == "vlc.exe"
            && players.iter().any(|(window, ..)| has_inside(window.handle, "VLC video"))
    };
    Some(Playing {
        app: name.into(),
        title: heard
            .map(|(window, ..)| song_in(&window.title))
            .find(|song| !song.is_empty())
            .unwrap_or_default()
            .into(),
        kind: Some(kind.unwrap_or_else(|| if shows_film() { "video" } else { "music" })),
        ..Default::default()
    })
}

// ── Keeping watch ────────────────────────────────────────────────────────────

fn look(told: Option<Playing>, page: &mut Page) -> Option<Playing> {
    let windows = windows_in_sight();
    let Some(mut it) = told else { return found(&windows) };
    if it.kind.is_none() {
        it.url = page.url_for(&it, address_of(&it, &windows));
    }
    Some(it)
}

fn keep_watch(tell: impl Fn(Option<Playing>)) -> Result<()> {
    // SAFETY: COM stays on for as long as the thread lives, which is as long as the program does.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let (mut sessions, mut last, mut page) = (None, None, Page::default());
    loop {
        let told = ask(&mut sessions).unwrap_or_else(|error| {
            crate::log(&format!("Windows does not say what is playing: {error}"));
            None
        });
        let news = look(told, &mut page);
        if news != last {
            tell(news.clone());
            last = news;
        }
        std::thread::sleep(EVERY);
    }
}

/// Looks every couple of seconds, on a thread of its own: players may take their time to answer. Tells
/// only when something changes.
pub fn watch(tell: impl Fn(Option<Playing>) + Send + 'static) {
    let watch = move || {
        if let Err(error) = keep_watch(tell) {
            crate::log(&format!("cannot tell what is playing: {error}"));
        }
    };
    let started =
        std::thread::Builder::new().name("media".into()).stack_size(256 * 1024).spawn(watch);
    if let Err(error) = started {
        crate::log(&format!("cannot tell what is playing: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The titles are the ones that Chrome, Edge and Firefox give in a real Windows.
    #[test]
    fn the_window_tells_the_page() {
        let youtube = Some("https://www.youtube.com/");
        let title = "How to build a shed";
        assert_eq!(
            address_in("(3) How to build a shed - YouTube - Google Chrome", title, "Some channel"),
            youtube
        );
        assert_eq!(
            address_in(
                "(3) How to build a shed - YouTube - Profile 1 - Microsoft\u{200b} Edge",
                title,
                "Some channel"
            ),
            youtube
        );
        assert_eq!(
            address_in("(3) How to build a shed - YouTube — Mozilla Firefox", title, ""),
            youtube
        );
        assert_eq!(
            address_in("Track - YouTube Music — Mozilla Firefox", "Track", "Somebody"),
            Some("https://music.youtube.com/")
        );
        let netflix = Some("https://www.netflix.com/");
        assert_eq!(address_in("Film | Netflix - Google Chrome", "Film | Netflix", ""), netflix);
        assert_eq!(address_in("Netflix - Google Chrome", "Netflix", ""), netflix);
    }

    #[test]
    fn a_song_with_its_artist_is_spotify() {
        let spotify = Some("https://open.spotify.com/");
        assert_eq!(address_in("Track • Somebody - Google Chrome", "Track", "Somebody"), spotify);
        assert_eq!(address_in("Track - Google Chrome", "Track", "Somebody"), Some(""));
    }

    #[test]
    fn a_window_about_something_else_tells_nothing() {
        assert_eq!(address_in("YouTube - Google Chrome", "Track", "Somebody"), None);
        assert_eq!(address_in("YouTube - Google Chrome", "", ""), None, "no title to look for");
        let page =
            address_in("Why YouTube is slow - Vimeo - Google Chrome", "Why YouTube is slow", "");
        assert_eq!(
            page,
            Some(""),
            "the name of a page inside the title of the video does not count"
        );
    }

    #[test]
    fn remembers_the_page_when_its_tab_goes_behind_another() {
        let youtube = "https://www.youtube.com/";
        let from = |app: &str, artist: &str| Playing {
            app: app.into(),
            artist: artist.into(),
            ..Default::default()
        };
        let mut page = Page::default();
        assert_eq!(page.url_for(&from("Chrome", "Somebody"), Some(youtube)), youtube);
        assert_eq!(
            page.url_for(&from("Chrome", "Another"), None),
            youtube,
            "the next video, on another tab"
        );
        assert_eq!(page.url_for(&from("firefox", "Somebody"), None), "", "another browser");
        assert_eq!(
            page.url_for(&from("Chrome", "Somebody"), Some("")),
            "",
            "now it is on a page that is not known"
        );
        assert_eq!(page.url_for(&from("Chrome", "vimeo.com"), Some("")), "vimeo.com");
        assert_eq!(page.url_for(&from("Chrome", "Mr. Somebody"), Some("")), "");
    }

    #[test]
    fn a_title_as_long_as_a_book_is_cut_short() {
        assert_eq!(short("¿Qué?"), "¿Qué?");
        assert_eq!(short(&"ñ ".repeat(50_000)).chars().count(), LONGEST);
    }

    #[test]
    fn firefox_has_a_number_for_a_name() {
        assert_eq!(name_of("308046B0AF4A39CB".into()), "firefox");
        assert_eq!(name_of("Spotify.exe".into()), "Spotify.exe");
    }

    #[test]
    fn believes_the_players_of_films_and_not_the_browsers() {
        let films = ["mpv.exe", "VideoLAN.VLC_paz6r1rewnh0a!App", "PotPlayerMini64.exe"];
        assert!(films.into_iter().all(is_trusted));
        assert!(!["Chrome", "MSEdge", "firefox", "Spotify.exe"].into_iter().any(is_trusted));
    }

    #[test]
    fn spaces_and_capitals_do_not_matter() {
        assert!(address_in("a  Song  -  YOUTUBE", "A Song", "").is_some());
    }

    #[test]
    fn a_title_does_not_count_inside_of_a_word() {
        assert_eq!(address_in("My phone is slow - Google Chrome", "One", "Somebody"), None);
        assert!(
            address_in("Phone, by One - YouTube", "One", "").is_some(),
            "the second time it is a word"
        );
        assert!(address_in("(1) ¿Qué? - YouTube", "¿Qué?", "").is_some(), "signs are not letters");
    }

    #[test]
    fn the_name_of_the_player_is_not_part_of_the_song() {
        assert_eq!(song_in("Alguien - Una canción - VLC media player"), "Alguien - Una canción");
        assert_eq!(song_in("Winamp Playlist Editor"), "");
    }
}
