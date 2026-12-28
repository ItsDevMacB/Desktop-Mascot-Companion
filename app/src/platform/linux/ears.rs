//! Listens to what the computer plays, to dance to its beat. It never hears the microphone, only listens
//! while there is something to dance to, and keeps nothing of what it hears: see rhythm.rs.
//!
//! It speaks the protocol of PulseAudio, which PipeWire speaks as well, and only the three things it has to
//! say: who it is, what it is called and that it wants to hear the default output.

use super::bus::wait_for;
use super::APP_ID;
use crate::rhythm::Rhythm;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Without a sound for this long, it may be coming out somewhere else: it looks again.
const SILENCE: Duration = Duration::from_secs(3);
const PATIENCE: Duration = Duration::from_secs(2);
/// How long it may take to notice that nobody wants it to listen any more.
const NAP: Duration = Duration::from_millis(200);
/// Below this nobody hears anything.
const FAINT: f32 = 1e-4;
const RATE: u32 = 48_000;
/// The sound comes in packets this long.
const PACKET_MS: u32 = 40;
/// The oldest version of the protocol with all that it needs. The others understand it.
const VERSION: u32 = 15;
const ERROR: u32 = 0;
const REPLY: u32 = 2;
const RECORD: u32 = 5;
const AUTH: u32 = 8;
const SET_NAME: u32 = 9;
const KILLED: u32 = 65;
const MOVED: u32 = 79;
const HEAD: usize = 20;
const NONE: u32 = u32::MAX;
/// 32 bits, from -1 to 1.
const FLOAT: u8 = 5;
/// Nothing that it asks for takes this long.
const LARGEST: usize = 1024 * 1024;

// ── What it says ─────────────────────────────────────────────────────────────

/// An order, piece by piece. Every piece has a letter before it that says what it is.
struct Order(Vec<u8>);

impl Order {
    fn new(order: u32, number: u32) -> Self {
        // The length is known at the end.
        let mut head = vec![0; 4];
        head.extend(NONE.to_be_bytes());
        head.extend([0; 12]);
        Self(head).number(order).number(number)
    }

    fn put(mut self, kind: u8, bytes: &[u8]) -> Self {
        self.0.push(kind);
        self.0.extend(bytes);
        self
    }

    fn number(self, it: u32) -> Self {
        self.put(b'L', &it.to_be_bytes())
    }

    fn text(self, it: &str) -> Self {
        self.put(b't', it.as_bytes()).zero()
    }

    fn zero(mut self) -> Self {
        self.0.push(0);
        self
    }

    fn flags<const N: usize>(mut self, them: [bool; N]) -> Self {
        self.0.extend(them.map(|it| if it { b'1' } else { b'0' }));
        self
    }

    fn bytes(self, it: &[u8]) -> Self {
        let mut order = self.put(b'x', &(it.len() as u32).to_be_bytes());
        order.0.extend(it);
        order
    }

    fn about(self, pairs: &[(&str, &str)]) -> Self {
        let start = self.put(b'P', &[]);
        let all = pairs.iter().fold(start, |order, (key, value)| {
            let value = [value.as_bytes(), &[0]].concat();
            order.text(key).number(value.len() as u32).bytes(&value)
        });
        all.put(b'N', &[])
    }

    fn done(mut self) -> Vec<u8> {
        let length = (self.0.len() - HEAD) as u32;
        self.0[..4].copy_from_slice(&length.to_be_bytes());
        self.0
    }
}

/// What it says of itself. With `node.virtual`, PipeWire tells that no program is recording anything of
/// yours: without it, KDE says that this one is using the microphone.
const ABOUT: &[(&str, &str)] = &[
    ("application.name", "Desk Buddy"),
    ("application.id", APP_ID),
    ("media.name", "The beat of the music"),
    ("node.virtual", "true"),
];

// ── Where it is ──────────────────────────────────────────────────────────────

/// The socket that an address names, if it is one of this computer: "unix:/a/b", "/a/b", and any of them
/// after the number of the computer between braces.
fn place_in(address: &str) -> Option<PathBuf> {
    let place = address.split_whitespace().next()?;
    let place = place.strip_prefix('{').and_then(|it| it.split_once('}')).map_or(place, |it| it.1);
    let place = place.strip_prefix("unix:").unwrap_or(place);
    place.starts_with('/').then(|| place.into())
}

fn places() -> impl Iterator<Item = PathBuf> {
    let of = |name: &str| std::env::var(name).ok().filter(|it| !it.is_empty());
    let named = of("PULSE_SERVER").and_then(|it| place_in(&it));
    let folder = of("PULSE_RUNTIME_PATH").map(|it| PathBuf::from(it).join("native"));
    let usual = of("XDG_RUNTIME_DIR").map(|it| PathBuf::from(it).join("pulse/native"));
    named.into_iter().chain(folder).chain(usual)
}

// ── What it is told ──────────────────────────────────────────────────────────

fn number_at(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).and_then(|it| it.try_into().ok()).map_or(0, u32::from_be_bytes)
}

/// An answer, piece by piece, each with its letter before it.
struct Pieces<'a>(&'a [u8]);

impl<'a> Pieces<'a> {
    fn take(&mut self, kind: u8, length: usize) -> Option<&'a [u8]> {
        let (_, rest) = self.0.split_first().filter(|(it, _)| **it == kind)?;
        let (taken, rest) = rest.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn number(&mut self) -> Option<u32> {
        self.take(b'L', 4).map(|it| number_at(it, 0))
    }

    fn text(&mut self) -> Option<&'a str> {
        let length = self.0.get(1..)?.iter().position(|it| *it == 0)?;
        let text = self.take(b't', length + 1)?;
        std::str::from_utf8(&text[..length]).ok()
    }

    /// The rate of the sound that is going to come.
    fn rate(&mut self) -> Option<u32> {
        self.take(b'a', 6).map(|it| number_at(it, 2))
    }

    /// What each channel is for.
    fn skip_channels(&mut self) -> Option<()> {
        let count = *self.0.get(1)? as usize;
        self.take(b'm', count + 1).map(drop)
    }
}

/// Its rate and where it comes from, out of the answer to asking for the sound.
fn agreed(answer: &[u8]) -> Option<(u32, &str)> {
    let mut pieces = Pieces(answer);
    // The kind of answer, its number, those of the stream and how it is going to be cut.
    (0..6).try_for_each(|_| pieces.number().map(drop))?;
    let rate = pieces.rate()?;
    pieces.skip_channels()?;
    pieces.number()?;
    Some((rate, pieces.text()?))
}

/// Where the sound comes from now that it has been moved.
fn moved_to(news: &[u8]) -> Option<&str> {
    let mut pieces = Pieces(news);
    (0..4).try_for_each(|_| pieces.number().map(drop))?;
    pieces.text()
}

/// What goes to some speakers, as heard from the inside. Anything else would be a microphone.
fn is_what_sounds(source: &str) -> bool {
    source.ends_with(".monitor")
}

// ── The sound ────────────────────────────────────────────────────────────────

struct Sound {
    stream: UnixStream,
    inbox: Vec<u8>,
    samples: Vec<f32>,
    rate: u32,
}

/// How it wants to hear the default output.
fn wish() -> Order {
    let spec = [&[FLOAT, 1][..], &RATE.to_be_bytes()].concat();
    Order::new(RECORD, 2)
        .put(b'a', &spec)
        // One channel, with everything in it.
        .put(b'm', &[1, 0])
        .number(NONE)
        .text("@DEFAULT_MONITOR@")
        .number(NONE)
        .flags([false])
        .number(RATE * PACKET_MS / 1000 * 4)
        // At the rate that the output has, without converting it. And nobody may move it anywhere else: when
        // some speakers go away, what was listening to them would be left with the microphone.
        .flags([false, false, false, true, false, true, false])
        // As soon as it sounds: PulseAudio would rather hand it over every couple of seconds.
        .flags([false, true])
        .about(ABOUT)
        .number(NONE)
        .flags([false])
        // It is no reason to keep the sound card awake.
        .flags([true, false])
}

impl Sound {
    fn open() -> io::Result<Self> {
        let place = places().find(|it| it.exists());
        let mut stream = UnixStream::connect(place.ok_or(io::ErrorKind::NotFound)?)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        // Who it is, the socket tells: the cookie is for those that come from another computer.
        let hello = Order::new(AUTH, 0).number(VERSION).bytes(&[0; 256]);
        Self::ask(&mut stream, hello)?;
        Self::ask(&mut stream, Order::new(SET_NAME, 1).about(ABOUT))?;
        let answer = Self::ask(&mut stream, wish())?;
        let (rate, source) = agreed(&answer).ok_or(io::ErrorKind::InvalidData)?;
        if !is_what_sounds(source) {
            return Err(io::Error::other("there is no output to listen to"));
        }
        stream.set_nonblocking(true)?;
        let rate = Some(rate).filter(|it| (8_000..=768_000).contains(it)).unwrap_or(RATE);
        Ok(Self { stream, inbox: Vec::new(), samples: Vec::new(), rate })
    }

    /// Says something and waits for the answer.
    fn ask(stream: &mut UnixStream, order: Order) -> io::Result<Vec<u8>> {
        stream.write_all(&order.done())?;
        loop {
            let mut head = [0; HEAD];
            stream.read_exact(&mut head)?;
            let length = number_at(&head, 0) as usize;
            if length > LARGEST {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut answer = vec![0; length];
            stream.read_exact(&mut answer)?;
            match number_at(&answer, 1) {
                _ if number_at(&head, 4) != NONE => {}
                REPLY => return Ok(answer),
                ERROR => {
                    let why = format!("the sound server says no: {}", number_at(&answer, 11));
                    return Err(io::Error::other(why));
                }
                // Some news that nobody has asked for.
                _ => {}
            }
        }
    }

    /// Hands over whatever has sounded since the last time. Says whether there was any.
    fn take(&mut self, mut hear: impl FnMut(&[f32])) -> io::Result<bool> {
        let mut chunk = [0; 16 * 1024];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(count) => self.inbox.extend(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        let (mut at, mut is_any) = (0, false);
        while let Some(head) = self.inbox.get(at..at + HEAD) {
            let (length, channel) = (number_at(head, 0) as usize, number_at(head, 4));
            if length > LARGEST {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let Some(data) = self.inbox.get(at + HEAD..at + HEAD + length) else { break };
            if channel != NONE {
                self.samples.clear();
                let samples = data.chunks_exact(4).map(|it| [it[0], it[1], it[2], it[3]]);
                self.samples.extend(samples.map(f32::from_le_bytes));
                is_any |= self.samples.iter().any(|it| it.abs() > FAINT);
                hear(&self.samples);
            } else {
                mind_news(data)?;
            }
            at += HEAD + length;
        }
        self.inbox.drain(..at);
        Ok(is_any)
    }
}

/// Something that nobody has asked for. It fails if there is nothing to listen to any more.
fn mind_news(data: &[u8]) -> io::Result<()> {
    match number_at(data, 1) {
        KILLED => Err(io::Error::other("the output is gone")),
        MOVED if !moved_to(data).is_some_and(is_what_sounds) => {
            Err(io::Error::other("it is not the output any more"))
        }
        _ => Ok(()),
    }
}

// ── The ears ─────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct Ears {
    /// Of the thread that is listening, if there is one: it leaves as soon as this is off.
    is_on: Option<Arc<AtomicBool>>,
}

impl Ears {
    /// Starts or stops listening. `tell` is called, on another thread, at every beat.
    pub fn listen(&mut self, wants: bool, tell: impl Fn() + Send + 'static) {
        if wants == self.is_on.is_some() {
            return;
        }
        if let Some(is_on) = self.is_on.take() {
            is_on.store(false, Ordering::Relaxed);
            return;
        }
        let is_on = Arc::new(AtomicBool::new(true));
        self.is_on = Some(is_on.clone());
        let follow = move || follow(&is_on, &tell);
        let thread = std::thread::Builder::new().name("ears".into()).stack_size(256 * 1024);
        if let Err(error) = thread.spawn(follow) {
            crate::log(&format!("cannot hear the music: {error}"));
        }
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        self.listen(false, || {});
    }
}

fn follow(is_on: &AtomicBool, tell: &dyn Fn()) {
    while is_on.load(Ordering::Relaxed) {
        if let Err(error) = listen(is_on, tell) {
            // Without a sound server, or with an output that has just gone away.
            crate::log(&format!("cannot hear the music: {error}"));
            std::thread::sleep(SILENCE);
        }
    }
}

/// Listens until it is told to stop or there is nothing to hear.
fn listen(is_on: &AtomicBool, tell: &dyn Fn()) -> io::Result<()> {
    let mut sound = Sound::open()?;
    let mut rhythm = Rhythm::new(sound.rate);
    let mut heard_at = Instant::now();
    while is_on.load(Ordering::Relaxed) && heard_at.elapsed() < SILENCE {
        if !wait_for(sound.stream.as_raw_fd(), libc::POLLIN, NAP)? {
            continue;
        }
        let mut has_fallen = false;
        if sound.take(|samples| has_fallen |= rhythm.hear(samples, 1))? {
            heard_at = Instant::now();
        }
        if has_fallen {
            tell();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(source: &str) -> Vec<u8> {
        let numbered = (0..4).fold(Order::new(REPLY, 2), |order, it| order.number(it));
        let spec = [&[FLOAT, 1][..], &44_100u32.to_be_bytes()].concat();
        let order = numbered.put(b'a', &spec).put(b'm', &[1, 0]).number(7).text(source);
        order.flags([false]).done()[HEAD..].to_vec()
    }

    #[test]
    fn reads_what_the_server_agrees_to() {
        let whole = answer("speakers.monitor");
        assert_eq!(agreed(&whole), Some((44_100, "speakers.monitor")));
        // The last one only says whether it sleeps.
        for length in 0..whole.len() - 1 {
            assert_eq!(agreed(&whole[..length]), None, "{length} bytes");
        }
    }

    #[test]
    fn never_listens_to_a_microphone() {
        assert!(is_what_sounds("alsa_output.pci-0000.analog-stereo.monitor"));
        assert!(!is_what_sounds("alsa_input.usb-microphone") && !is_what_sounds(""));
        let moved = |to: &str| {
            let order = Order::new(MOVED, NONE).number(0).number(3).text(to).flags([false]);
            mind_news(&order.done()[HEAD..])
        };
        assert!(moved("speakers.monitor").is_ok() && moved("microphone").is_err());
        assert!(mind_news(&Order::new(KILLED, NONE).number(0).done()[HEAD..]).is_err());
    }

    #[test]
    fn an_order_says_how_long_it_is() {
        let order = wish().done();
        assert_eq!(number_at(&order, 0) as usize, order.len() - HEAD);
        assert_eq!((number_at(&order, 4), number_at(&order, 21)), (NONE, RECORD));
    }

    #[test]
    fn finds_the_socket_of_the_sound_server() {
        let place = Some(PathBuf::from("/run/pulse/native"));
        for address in ["unix:/run/pulse/native", "/run/pulse/native", "{a1}unix:/run/pulse/native"]
        {
            assert_eq!(place_in(address), place);
        }
        assert_eq!(place_in("tcp:somewhere:4713"), None);
        assert_eq!(place_in(""), None);
    }
}
