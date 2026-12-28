//! A bus for the tests, that has nothing to do with the one of whoever runs them and starts no program. Where
//! there is no dbus-daemon, the tests that need it have nothing to say.

use super::{session, wait_for, Bus, Error, Kind, Message, Result};
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(10);
const NAP: Duration = Duration::from_millis(5);

thread_local! {
    static SHARED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The one that `session` connects to on this thread.
pub fn shared() -> Result<Bus> {
    let address = SHARED.with_borrow(Clone::clone);
    let nowhere = || Error::from(std::io::Error::from(std::io::ErrorKind::NotFound));
    Bus::connect(&address.ok_or_else(nowhere)?, PATIENCE)
}

pub struct Daemon {
    process: Child,
    folder: PathBuf,
}

impl Daemon {
    pub fn start() -> Option<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("buddy-bus-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).ok()?;
        let (rules, socket) = (folder.join("bus.conf"), folder.join("bus"));
        let text = format!(
            "<busconfig><type>session</type><listen>unix:path={}</listen>\
             <policy context=\"default\"><allow send_destination=\"*\"/><allow own=\"*\"/>\
             </policy></busconfig>",
            socket.display()
        );
        std::fs::write(&rules, text).ok()?;
        let process = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", rules.display()))
            .args(["--nofork", "--nopidfile"])
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let daemon = Self { process, folder };
        assert!(comes_true(|| socket.exists()), "dbus-daemon does not start");
        Some(daemon)
    }

    fn address(&self) -> String {
        format!("unix:path={}", self.folder.join("bus").display())
    }

    pub fn connect(&self) -> Bus {
        let mut last = None;
        comes_true(|| {
            last = Bus::connect(&self.address(), PATIENCE).ok();
            last.is_some()
        });
        last.expect("the private bus answers")
    }

    /// From now on it is the one of `session` on this thread.
    pub fn share(&self) {
        drop(self.connect());
        SHARED.set(Some(self.address()));
        session::hang_up();
    }

    /// Somebody else in the bus, with that name, on a thread of its own.
    pub fn serve(
        &self,
        name: &str,
        mut answer: impl FnMut(&Message) -> Vec<Message> + Send + 'static,
    ) -> Fake {
        let mut bus = self.connect();
        assert!(bus.claim(name).unwrap());
        let (mouth, orders) = channel::<Message>();
        let (is_on, own) = (Arc::new(AtomicBool::new(true)), bus.name.clone());
        let is_wanted = is_on.clone();
        let thread = std::thread::spawn(move || {
            while is_wanted.load(Ordering::Relaxed) {
                orders.try_iter().for_each(|it| drop(bus.send(&it).unwrap()));
                while let Some(message) = bus.next().unwrap() {
                    if message.kind != Kind::Signal {
                        answer(&message).iter().for_each(|it| drop(bus.send(it).unwrap()));
                    }
                }
                wait_for(bus.fd(), libc::POLLIN, NAP).unwrap();
            }
        });
        Fake { mouth, is_on, thread: Some(thread), name: own }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub struct Fake {
    mouth: Sender<Message>,
    is_on: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// ":1.42"
    pub name: String,
}

impl Fake {
    pub fn say(&self, message: Message) {
        self.mouth.send(message).expect("it is still there");
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.is_on.store(false, Ordering::Relaxed);
        let is_sound = self.thread.take().is_none_or(|it| it.join().is_ok());
        assert!(is_sound || std::thread::panicking(), "the fake one has failed");
    }
}

pub fn comes_true(mut is_so: impl FnMut() -> bool) -> bool {
    let since = Instant::now();
    while since.elapsed() < PATIENCE {
        if is_so() {
            return true;
        }
        std::thread::sleep(NAP);
    }
    false
}

/// The same, letting `session` have its turns, as the loop does.
pub fn comes_to_be(mut is_so: impl FnMut() -> bool) -> bool {
    comes_true(|| {
        session::fd();
        session::mind();
        is_so()
    })
}
