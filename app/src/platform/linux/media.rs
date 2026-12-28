//! What is playing, in any player and any browser. Every player of Linux tells it over D-Bus in the same way,
//! MPRIS: its name starts by `org.mpris.MediaPlayer2.` and it gives notice of each change. Nobody has to look
//! every so often.

use super::bus::{text, wait_for, Bus, Kind, Message, Result, Value, DAEMON, PROPERTIES};
use crate::playing::Playing;
use std::collections::HashMap;
use std::time::Duration;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const ROOT: &str = "org.mpris.MediaPlayer2";
/// Repeats what the others say.
const ECHOES: &[&str] = &["playerctld"];
/// The most names of things that have changed that are looked at.
const MOST: usize = 64;
/// The longest title, in characters.
const LONGEST: usize = 300;

/// How long a player gets to answer the bus, and how long until it looks for a bus that is not there.
const PATIENCE: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_secs(30);
/// It has nothing to do until something comes: this is only so as not to wait for ever.
const LONG: Duration = Duration::from_secs(60);
/// Files that have a picture that moves, and files that do not.
const FILMS: &[&str] =
    &["mkv", "mp4", "webm", "avi", "mov", "m4v", "mpg", "mpeg", "wmv", "flv", "ogv"];
const SONGS: &[&str] = &["mp3", "flac", "ogg", "oga", "opus", "m4a", "wav", "aac", "wma"];

#[derive(Default, Debug)]
struct Player {
    /// ":1.42". It signs with this what it tells.
    owner: String,
    identity: String,
    entry: String,
    is_playing: bool,
    /// The larger, the later it started to play.
    turn: u32,
    title: String,
    artist: String,
    album: String,
    url: String,
}

#[derive(Default)]
pub struct Players {
    /// By their name in the bus, without the prefix.
    all: HashMap<String, Player>,
    /// Questions without an answer yet, and about whom they are.
    asked: HashMap<u32, String>,
    turns: u32,
    last: Option<Playing>,
}

/// What a page says of itself goes all the way to the menu, and it may be as long as it wants.
fn short(text: &str) -> String {
    text.chars().take(LONGEST).collect()
}

/// Only a file of your own says for sure what it is. For the rest, lib/media.luau knows how to tell. A film
/// does not come out of a record: that may be a music video.
fn kind_of(url: &str, album: &str) -> Option<&'static str> {
    let file = url.strip_prefix("file://")?;
    let ending = file.rsplit_once('.')?.1.to_ascii_lowercase();
    if SONGS.contains(&ending.as_str()) {
        return Some("music");
    }
    (album.is_empty() && FILMS.contains(&ending.as_str())).then_some("video")
}

impl Player {
    /// Takes in whatever the table has, and only that.
    fn learn(&mut self, table: &Value, turns: &mut u32) {
        let set = |key: &str, to: &mut String| {
            if let Some(value) = table.get(key).and_then(Value::text) {
                *to = short(value);
            }
        };
        set("Identity", &mut self.identity);
        set("DesktopEntry", &mut self.entry);
        if let Some(status) = table.get("PlaybackStatus").and_then(Value::text) {
            let is_playing = status == "Playing";
            if is_playing && !self.is_playing {
                *turns += 1;
                self.turn = *turns;
            }
            self.is_playing = is_playing;
        }
        if let Some(about) = table.get("Metadata") {
            // It always comes whole: what is not there any more is gone.
            let of =
                |key: &str| about.get(key).and_then(Value::text).map(short).unwrap_or_default();
            (self.title, self.album, self.url) =
                (of("xesam:title"), of("xesam:album"), of("xesam:url"));
            // It should be a list, but there are players that only give a text.
            self.artist = about.get("xesam:artist").map_or(String::new(), |artist| {
                let first = artist.items().first().unwrap_or(artist);
                first.text().map(short).unwrap_or_default()
            });
        }
    }
}

impl Players {
    /// Asks who is there and to be told from now on.
    pub fn start(bus: &mut Bus) -> Result<Self> {
        bus.listen(&format!(
            "type='signal',sender='{DAEMON}',interface='{DAEMON}',member='NameOwnerChanged',\
             arg0namespace='{ROOT}'"
        ))?;
        bus.listen(&format!(
            "type='signal',interface='{PROPERTIES}',member='PropertiesChanged',path='{PATH}'"
        ))?;
        let mut players = Self::default();
        let names = bus.ask_daemon("ListNames", vec![])?;
        for name in names.first().map_or(&[][..], Value::items).iter().filter_map(Value::text) {
            if name.starts_with(PREFIX) {
                let owner = bus.owner_of(name)?.unwrap_or_default();
                players.meet(bus, name, owner)?;
            }
        }
        Ok(players)
    }

    fn meet(&mut self, bus: &mut Bus, name: &str, owner: String) -> Result<()> {
        let Some(short) = name.strip_prefix(PREFIX) else { return Ok(()) };
        if ECHOES.contains(&short) {
            return Ok(());
        }
        self.all.remove(short);
        if owner.is_empty() {
            return Ok(());
        }
        self.all.insert(short.into(), Player { owner, ..Player::default() });
        [ROOT, PLAYER].into_iter().try_for_each(|about| self.ask(bus, short, about))
    }

    /// Without waiting for the answer: a player that has hung would keep the others from being noticed.
    fn ask(&mut self, bus: &mut Bus, name: &str, about: &str) -> Result<()> {
        let to = format!("{PREFIX}{name}");
        let question = Message::call(&to, PATH, PROPERTIES, "GetAll", vec![text(about)]);
        self.asked.insert(bus.send(&question)?, name.into());
        Ok(())
    }

    /// Takes any message that comes from the bus. Says what is playing, if that is news.
    pub fn hear(&mut self, bus: &mut Bus, message: &Message) -> Result<Option<Option<Playing>>> {
        if let Some(name) = self.asked.remove(&message.reply_to) {
            if let (Kind::Reply, Some(player)) = (message.kind, self.all.get_mut(&name)) {
                player.learn(message.arg(0), &mut self.turns);
            }
        } else if message.is(DAEMON, "NameOwnerChanged") {
            let (name, owner) = (message.arg(0).text(), message.arg(2).text());
            self.meet(bus, name.unwrap_or_default(), owner.unwrap_or_default().into())?;
        } else if message.is(PROPERTIES, "PropertiesChanged") && message.path == PATH {
            let Some((name, player)) =
                self.all.iter_mut().find(|(_, player)| player.owner == message.sender)
            else {
                return Ok(None);
            };
            player.learn(message.arg(1), &mut self.turns);
            // It may only say that something is not as it was: it has to be asked.
            let vague: Vec<&str> =
                message.arg(2).items().iter().filter_map(Value::text).take(MOST).collect();
            let is_vague = vague.contains(&"Metadata") || vague.contains(&"PlaybackStatus");
            // There are players that take their name before they are ready to answer.
            let is_nameless = player.identity.is_empty() && player.entry.is_empty();
            let name = name.clone();
            if is_nameless && !self.asked.values().any(|it| *it == name) {
                self.ask(bus, &name, ROOT)?;
            }
            if is_vague {
                self.ask(bus, &name, PLAYER)?;
            }
        } else {
            return Ok(None);
        }
        let now = self.playing();
        if now == self.last {
            return Ok(None);
        }
        self.last = now.clone();
        Ok(Some(now))
    }

    /// The last one that started to play. Of two that play the same, as a browser and its extension do, the
    /// one that knows the address.
    fn playing(&self) -> Option<Playing> {
        let playing = || self.all.iter().filter(|(_, player)| player.is_playing);
        let (_, last) = playing().max_by_key(|(_, player)| player.turn)?;
        let (name, it) = playing()
            .filter(|(_, player)| player.title == last.title)
            .max_by_key(|(_, player)| (!player.url.is_empty(), player.turn))?;
        Some(Playing {
            app: format!("{PREFIX}{name} {} {}", it.identity, it.entry),
            title: it.title.clone(),
            artist: it.artist.clone(),
            album: it.album.clone(),
            url: it.url.clone(),
            kind: kind_of(&it.url, &it.album),
        })
    }
}

/// Tells what is playing, until the bus is gone.
fn follow(bus: &mut Bus, tell: &impl Fn(Option<Playing>)) -> Result<()> {
    let mut players = Players::start(bus)?;
    loop {
        while let Some(message) = bus.next()? {
            if let Some(news) = players.hear(bus, &message)? {
                tell(news);
            }
        }
        wait_for(bus.fd(), libc::POLLIN, LONG)?;
    }
}

/// Calls `tell`, from a thread of its own, every time that what is playing changes.
pub fn watch(tell: impl Fn(Option<Playing>) + Send + 'static) {
    let watch = move || loop {
        let outcome = Bus::session(PATIENCE).and_then(|mut bus| follow(&mut bus, &tell));
        if let Err(error) = outcome {
            crate::log(&format!("it does not know what is playing: {error}"));
        }
        tell(None);
        std::thread::sleep(PAUSE);
    };
    let thread = std::thread::Builder::new().name("media".into()).stack_size(256 * 1024);
    if let Err(error) = thread.spawn(watch) {
        crate::log(&format!("it does not know what is playing: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::super::bus::testing::Daemon;
    use super::super::bus::{table, texts};
    use super::*;
    use std::sync::mpsc::channel;

    fn song(title: &str, url: &str) -> Value {
        let mut about = vec![("xesam:title", text(title)), ("xesam:artist", texts(["Somebody"]))];
        if !url.is_empty() {
            about.push(("xesam:url", text(url)));
        }
        table([("PlaybackStatus", text("Playing")), ("Metadata", table(about))])
    }

    fn players(them: &[(&str, Value)]) -> Players {
        let mut players = Players::default();
        for (name, about) in them {
            let mut player = Player::default();
            player.learn(about, &mut players.turns);
            players.all.insert(name.to_string(), player);
        }
        players
    }

    #[test]
    fn the_last_one_to_start_is_the_one_that_counts() {
        let mut players = players(&[("a", song("One", "")), ("b", song("Two", ""))]);
        assert_eq!(players.playing().unwrap().title, "Two");
        let stop = table([("PlaybackStatus", text("Paused"))]);
        players.all.get_mut("b").unwrap().learn(&stop, &mut 0);
        assert_eq!(players.playing().unwrap().title, "One");
        players.all.get_mut("a").unwrap().learn(&stop, &mut 0);
        assert_eq!(players.playing(), None);
    }

    #[test]
    fn of_a_browser_and_its_extension_the_one_that_knows_the_address() {
        let url = "https://music.youtube.com/watch?v=x";
        let players = players(&[("plasma", song("One", url)), ("chromium", song("One", ""))]);
        assert_eq!(players.playing().unwrap().url, url);
    }

    #[test]
    fn makes_do_with_an_artist_that_is_not_a_list() {
        let about = table([("xesam:title", text("One")), ("xesam:artist", text("Somebody"))]);
        let mut player = Player::default();
        player.learn(&table([("Metadata", about)]), &mut 0);
        assert_eq!((player.title.as_str(), player.artist.as_str()), ("One", "Somebody"));
        player.learn(&table([("Metadata", table([]))]), &mut 0);
        assert_eq!(player.title, "", "what is not there any more is gone");
    }

    #[test]
    fn only_a_file_of_yours_says_for_sure_what_it_is() {
        assert_eq!(kind_of("file:///home/a/One%20film.MKV", ""), Some("video"));
        assert_eq!(kind_of("file:///home/a/song.flac", "Record"), Some("music"));
        assert_eq!(kind_of("file:///home/a/video.mp4", "Record"), None);
        assert_eq!(kind_of("https://a.b/film.mp4", ""), None);
        assert_eq!(kind_of("file:///home/a/thing", ""), None);
    }

    #[test]
    fn hears_a_player_from_when_it_comes_until_it_goes() {
        let Some(daemon) = Daemon::start() else { return };
        let (told, news) = channel();
        let mut bus = daemon.connect();
        // It ends when the bus does.
        std::thread::spawn(move || follow(&mut bus, &|it| drop(told.send(it))));
        let next = || news.recv_timeout(PATIENCE).expect("there is news");
        let player = |name: &str, title: &'static str| {
            daemon.serve(&format!("{PREFIX}{name}"), move |message| {
                let about = match message.arg(0).text() {
                    Some(PLAYER) => song(title, ""),
                    _ => table([("Identity", text("Some player"))]),
                };
                vec![message.reply(vec![about])]
            })
        };
        let one = player("one", "One");
        assert_eq!(next().expect("it plays").title, "One");
        let echo = player("playerctld", "An echo");
        let change = |changed: Value, vague: &[&str]| {
            let body = vec![text(PLAYER), changed, texts(vague.iter().copied())];
            Message::signal(PATH, PROPERTIES, "PropertiesChanged", body)
        };
        echo.say(change(song("An echo", ""), &[]));
        one.say(change(table([("PlaybackStatus", text("Paused"))]), &[]));
        assert_eq!(next(), None, "it has stopped, and nobody hears an echo");
        one.say(change(table([]), &["PlaybackStatus"]));
        let again = next().expect("it was asked, and said that it plays");
        assert!(again.app.contains("Some player") && again.app.starts_with(PREFIX));
        drop(one);
        assert_eq!(next(), None, "it has gone");
    }
}
