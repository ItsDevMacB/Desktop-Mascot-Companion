//! New versions: looks for them now and then, brings the one that you say yes to and checks that it is what
//! it says. Putting it in its place is up to each system. While there is nothing to do, there is nothing
//! here: every errand has a thread of its own, which goes away with it.

use crate::platform;
use crate::release::{Release, HOME, LONGEST_NEWS};
use crate::Fallible;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The first time it lets the computer start in peace. Then it looks this often.
const FIRST: Duration = Duration::from_secs(45);
const EVERY: Duration = Duration::from_secs(60 * 60);
/// After opening the menu, only if it has not looked for this long.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// It says how much it has brought in steps like this.
const STEP: f64 = 0.02;

/// How far it has got with the next version.
#[derive(Clone, PartialEq, Debug)]
pub enum Stage {
    /// There is none, or nobody knows yet.
    Nothing,
    Offered(Release),
    /// How much of it is here, from 0 to 1.
    Bringing(Release, f64),
    /// It is here, whole, and waits for its moment.
    Here(Release, PathBuf),
}

/// What an errand has to say.
enum Word {
    Looked(Result<Release, String>),
    Brought(f64),
    Done(Result<PathBuf, String>),
}

/// What has changed, for the pet, the menu and the notices.
#[derive(PartialEq, Debug)]
pub enum Change {
    /// There is a new one, or you asked and it is the one that was known already.
    Offer,
    Progress(f64),
    Here,
    Failed,
    /// You asked, and there is nothing new, or there was no way to know.
    UpToDate,
    Unknown,
}

type Words = Arc<Mutex<Vec<Word>>>;
/// What an errand calls when it has said something.
pub type Bell = Arc<dyn Fn() + Send + Sync>;

pub struct Updates {
    home: String,
    folder: PathBuf,
    words: Words,
    bell: Bell,
    stage: Stage,
    is_looking: bool,
    is_asked: bool,
    looked: Option<Instant>,
    next: Instant,
}

/// Where the releases are. Only the tests look somewhere else, and only in this same computer.
fn home() -> String {
    let other = std::env::var("DESK_BUDDY_RELEASES").ok();
    other.filter(|it| it.starts_with("http://127.0.0.1:")).unwrap_or_else(|| HOME.into())
}

fn look(home: &str) -> Fallible<Release> {
    let mut text = Vec::new();
    platform::fetch(&format!("{home}/latest/download/latest.json"), &mut |piece| {
        text.extend_from_slice(piece);
        let is_short = text.len() <= LONGEST_NEWS;
        is_short.then_some(()).ok_or_else(|| "the news are too long".into())
    })?;
    Release::read(&text, platform::parcel())
}

/// Brings the file of a version into `folder`. Until it is whole and checked it has another name.
fn bring(
    release: &Release,
    home: &str,
    folder: &Path,
    tell: &mut dyn FnMut(f64),
) -> Fallible<PathBuf> {
    let (Some(parcel), Some(address)) = (&release.parcel, release.address(home)) else {
        return Err("there is no file for this system".into());
    };
    fs::create_dir_all(folder)?;
    let (whole, part) = (folder.join(&parcel.name), folder.join(format!("{}.part", parcel.name)));
    let mut file = fs::File::create(&part)?;
    let (mut scale, mut told) = (parcel.scale(), 0.0);
    platform::fetch(&address, &mut |piece| {
        file.write_all(piece)?;
        let done = scale.add(piece)?;
        if done - told >= STEP {
            told = done;
            tell(done);
        }
        Ok(())
    })?;
    scale.close()?;
    file.sync_all()?;
    drop(file);
    fs::rename(&part, &whole)?;
    Ok(whole)
}

impl Updates {
    /// `bell` rings on another thread every time that there is something to hear.
    pub fn new(folder: PathBuf, bell: Bell) -> Self {
        Self {
            home: home(),
            folder,
            words: Words::default(),
            bell,
            stage: Stage::Nothing,
            is_looking: false,
            is_asked: false,
            looked: None,
            next: Instant::now() + FIRST,
        }
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn is_looking(&self) -> bool {
        self.is_looking
    }

    /// Runs an errand on a thread of its own.
    fn send(&self, name: &str, errand: impl FnOnce(&dyn Fn(Word)) + Send + 'static) {
        let (words, bell) = (self.words.clone(), self.bell.clone());
        let run = move || {
            errand(&|word| {
                words.lock().unwrap_or_else(PoisonError::into_inner).push(word);
                bell();
            })
        };
        if let Err(error) = std::thread::Builder::new().name(name.into()).spawn(run) {
            crate::log(&format!("no thread for the {name}: {error}"));
        }
    }

    fn start_looking(&mut self) {
        let may_look = matches!(self.stage, Stage::Nothing | Stage::Offered(_));
        if !self.is_looking && may_look {
            self.is_looking = true;
            self.next = Instant::now() + EVERY;
            let home = self.home.clone();
            let look = move || look(&home).map_err(|error| error.to_string());
            self.send("news", move |tell| tell(Word::Looked(look())));
        }
    }

    /// Looks for a new version if it is about time.
    pub fn mind(&mut self, wants: bool) {
        if wants && Instant::now() >= self.next {
            self.start_looking();
        }
    }

    /// You have opened the menu: that is a good moment to have fresh news.
    pub fn freshen(&mut self, wants: bool) {
        if wants && self.looked.is_none_or(|at| at.elapsed() > FRESH) {
            self.start_looking();
        }
    }

    /// You want to know right now.
    pub fn ask(&mut self) {
        self.is_asked = true;
        self.start_looking();
    }

    /// Brings the version that there is. Says whether it is on its way.
    pub fn accept(&mut self) -> bool {
        let Stage::Offered(release) = &self.stage else { return false };
        let (release, home, folder) = (release.clone(), self.home.clone(), self.folder.clone());
        self.stage = Stage::Bringing(release.clone(), 0.0);
        self.send("update", move |tell| {
            let brought = bring(&release, &home, &folder, &mut |done| tell(Word::Brought(done)));
            tell(Word::Done(brought.map_err(|error| error.to_string())));
        });
        true
    }

    /// Goes back to offering it: something went wrong while putting it in its place.
    pub fn give_back(&mut self) {
        if let Stage::Bringing(release, _) | Stage::Here(release, _) = &self.stage {
            self.stage = Stage::Offered(release.clone());
        }
    }

    /// What the errands have said since the last time.
    pub fn hear(&mut self) -> Vec<Change> {
        let words = std::mem::take(&mut *self.words.lock().unwrap_or_else(PoisonError::into_inner));
        words.into_iter().filter_map(|word| self.take(word)).collect()
    }

    fn take(&mut self, word: Word) -> Option<Change> {
        match word {
            Word::Looked(told) => self.take_news(told),
            Word::Brought(done) => {
                let Stage::Bringing(_, before) = &mut self.stage else { return None };
                *before = done;
                Some(Change::Progress(done))
            }
            Word::Done(Ok(path)) => {
                let Stage::Bringing(release, _) = &self.stage else { return None };
                self.stage = Stage::Here(release.clone(), path);
                Some(Change::Here)
            }
            Word::Done(Err(error)) => {
                crate::log(&format!("the new version did not arrive: {error}"));
                self.give_back();
                Some(Change::Failed)
            }
        }
    }

    fn take_news(&mut self, told: Result<Release, String>) -> Option<Change> {
        self.is_looking = false;
        self.looked = Some(Instant::now());
        let is_asked = std::mem::take(&mut self.is_asked);
        match told {
            Ok(release) if release.is_news() => {
                let version = release.version;
                let is_same = matches!(&self.stage, Stage::Offered(it) if it.version == version);
                self.stage = Stage::Offered(release);
                (is_asked || !is_same).then_some(Change::Offer)
            }
            Ok(_) => {
                self.stage = Stage::Nothing;
                is_asked.then_some(Change::UpToDate)
            }
            Err(error) => {
                // Without a connection it happens every hour: it is no reason to bother anybody.
                crate::trace(|| format!("no news of new versions: {error}"));
                is_asked.then_some(Change::Unknown)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::Version;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// A folder of its own, which goes away with it.
    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The releases, in this same computer: what there is at each address. As in GitHub, the news are found
    /// after being sent somewhere else.
    fn releases(files: Vec<(String, Vec<u8>)>) -> String {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let home = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut visit in door.incoming().flatten() {
                let mut lines = BufReader::new(visit.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| line.is_ok_and(|line| !line.is_empty())) {}
                let asked = first.split(' ').nth(1).unwrap().to_string();
                let found = files.iter().find(|(address, _)| *address == asked);
                let (head, body) = match (found, asked.strip_prefix("/latest/")) {
                    (Some((_, body)), _) => ("200 OK".into(), body.as_slice()),
                    (_, Some(rest)) => (format!("302 Found\r\nLocation: /real/{rest}"), &b""[..]),
                    _ => ("404 Not Found".into(), &b"nothing here"[..]),
                };
                let length = body.len();
                let head = format!("HTTP/1.1 {head}\r\nContent-Length: {length}\r\n");
                let _ = visit.write_all(format!("{head}Connection: close\r\n\r\n").as_bytes());
                let _ = visit.write_all(body);
            }
        });
        home
    }

    /// One whose releases are `files`. The bell does nothing: here it is asked over and over.
    fn updates(name: &str, files: Vec<(String, Vec<u8>)>) -> (Updates, Folder) {
        let folder = std::env::temp_dir().join(format!("desk-buddy-{}-{name}", std::process::id()));
        let mut updates = Updates::new(folder.clone(), Arc::new(|| {}));
        updates.home = releases(files);
        (updates, Folder(folder))
    }

    fn wait(updates: &mut Updates, is_it: impl Fn(&Change) -> bool) -> Vec<Change> {
        let (start, mut heard) = (Instant::now(), Vec::new());
        while start.elapsed() < Duration::from_secs(20) {
            heard.extend(updates.hear());
            if heard.iter().any(&is_it) {
                return heard;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("it never came: {heard:?}");
    }

    /// The digest is the one of `file`, whatever is really sent.
    fn news(version: &str, file: &[u8]) -> (String, Vec<u8>) {
        use sha2::{Digest, Sha256};
        let digest: String = Sha256::digest(file).iter().map(|it| format!("{it:02x}")).collect();
        let kind = platform::parcel().unwrap_or("nothing");
        let text = serde_json::json!({
            "version": version,
            "files": { kind: { "name": "next", "size": file.len(), "sha256": digest } },
        });
        ("/real/download/latest.json".into(), text.to_string().into_bytes())
    }

    #[test]
    fn finds_a_new_version_and_brings_it() {
        let file: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let address = "/download/v9.8.7/next".to_string();
        let (mut updates, _folder) =
            updates("whole", vec![news("9.8.7", &file), (address, file.clone())]);
        updates.ask();
        assert!(updates.is_looking());
        wait(&mut updates, |it| *it == Change::Offer);
        if platform::parcel().is_none() {
            return;
        }
        assert!(updates.accept() && !updates.accept(), "once is enough");
        let heard = wait(&mut updates, |it| *it == Change::Here);
        assert!(heard.iter().any(|it| matches!(it, Change::Progress(done) if *done > 0.0)));
        let Stage::Here(release, path) = updates.stage() else { panic!("{:?}", updates.stage()) };
        assert_eq!(Some(release.version), Version::parse("9.8.7"));
        assert_eq!(fs::read(path).unwrap(), file);
    }

    #[test]
    fn a_file_that_is_not_the_one_never_gets_its_name() {
        if platform::parcel().is_none() {
            return;
        }
        let address = "/download/v9.8.7/next".to_string();
        let (mut updates, folder) =
            updates("other", vec![news("9.8.7", b"good"), (address, b"evil".to_vec())]);
        updates.ask();
        wait(&mut updates, |it| *it == Change::Offer);
        updates.accept();
        wait(&mut updates, |it| *it == Change::Failed);
        assert!(!folder.0.join("next").exists());
        assert!(matches!(updates.stage(), Stage::Offered(_)), "it can be tried again");
    }

    #[test]
    fn it_only_speaks_when_there_is_something_to_say_or_you_ask() {
        let (mut updates, _folder) = updates("same", vec![news(env!("CARGO_PKG_VERSION"), b"x")]);
        updates.ask();
        wait(&mut updates, |it| *it == Change::UpToDate);
        updates.start_looking();
        while updates.is_looking() {
            assert_eq!(updates.hear(), [], "nobody asked");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(updates.stage(), &Stage::Nothing);
        updates.home = releases(Vec::new());
        updates.ask();
        wait(&mut updates, |it| *it == Change::Unknown);
    }

    #[test]
    fn offers_the_same_version_once_unless_you_ask() {
        let (mut updates, _folder) = updates("twice", vec![news("9.8.7", b"x")]);
        updates.start_looking();
        wait(&mut updates, |it| *it == Change::Offer);
        updates.start_looking();
        while updates.is_looking() {
            assert_eq!(updates.hear(), []);
            std::thread::sleep(Duration::from_millis(5));
        }
        updates.ask();
        wait(&mut updates, |it| *it == Change::Offer);
    }
}
