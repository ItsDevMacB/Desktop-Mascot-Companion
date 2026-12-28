//! The program itself: joins the pet, its senses and its menu, and says when each one has its turn.

mod coming;
mod feeling;
mod menus;
mod orders;
mod renewing;

use crate::claude::Claude;
use crate::config::Config;
use crate::event::{Event, Key, PanelEvent};
use crate::geometry::Output;
use crate::page::{any_trick, Action, Sight};
use crate::panel::Panel;
use crate::pet::{Pet, HELD, STANDING};
use crate::platform::{self, choose_output, output_at_hand, outputs};
use crate::platform::{Chat, Cover, Ears, Main, Processor, Tray, Turn, Wake};
use crate::playing::Playing;
use crate::script::Script;
use crate::text::Texts;
use crate::updates::Updates;
use crate::Fallible;
use renewing::Renewal;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Media = Arc<Mutex<Option<Playing>>>;
/// Whether Claude is answering in its chat, as claude.rs wants to hear it.
type ChatNews = Arc<Mutex<Option<bool>>>;

const SECOND: Duration = Duration::from_secs(1);
/// The presses are told in batches, on the beat of the clock: that way they do not tell when each was.
const KEYS_MS: u128 = 500;

struct App {
    config: Config,
    texts: Texts,
    epoch: Instant,
    main: Main,
    output: Output,
    cover: Cover,
    script: Script,
    pet: Option<Pet>,
    panel: Option<Panel>,
    panel_closed: Option<Instant>,
    tray: Option<Tray>,
    /// How many menus of the icon are open: asking for another one closes the one before, but a bit later.
    tray_menus: u32,
    doing: String,
    media: Media,
    playing: Option<Playing>,
    /// "music" or "video".
    media_kind: Option<String>,
    ears: Ears,
    processor: Processor,
    claude: Claude,
    chat: Chat,
    chat_news: ChatNews,
    agent: (String, Instant),
    updates: Updates,
    renewal: Renewal,
    is_listening: bool,
    is_away: bool,
    was_draining: Option<bool>,
    hot_looks: u32,
    ticks: u32,
    next_second: Instant,
    next_drawing: Instant,
    should_quit: bool,
}

/// Milliseconds since then.
fn clock_from(epoch: Instant) -> impl Fn() -> f64 {
    move || epoch.elapsed().as_secs_f64() * 1000.0
}

impl App {
    // Some of these are only a name on one system, and hold something on the other.
    #[allow(clippy::default_constructed_unit_structs)]
    fn new(config: Config, main: Main) -> Fallible<Self> {
        let epoch = Instant::now();
        let output = choose_output(&[config.text("monitor"), config.text("home")])
            .ok_or("there is no monitor")?;
        let script = Script::new(clock_from(epoch))?;
        script.configure(&config, &output)?;
        let bell = platform::waker(main, Wake::Update);
        Ok(Self {
            config,
            texts: Texts::load(),
            epoch,
            main,
            output,
            cover: Cover::default(),
            script,
            pet: None,
            panel: None,
            panel_closed: None,
            tray: None,
            tray_menus: 0,
            doing: STANDING.into(),
            media: Media::default(),
            playing: None,
            media_kind: None,
            ears: Ears::default(),
            processor: Processor::default(),
            claude: Claude::new(),
            chat: Chat::default(),
            chat_news: ChatNews::default(),
            agent: ("idle".into(), epoch),
            updates: Updates::new(platform::download_folder(), std::sync::Arc::new(bell)),
            renewal: Renewal::default(),
            is_listening: false,
            is_away: false,
            was_draining: None,
            hot_looks: 0,
            ticks: 0,
            next_second: epoch,
            next_drawing: epoch,
            should_quit: false,
        })
    }

    fn tell(&self, key: &str, value: Value) {
        if let Err(error) = self.script.set(key, &value) {
            crate::log(&format!("{key}: {error}"));
        }
    }

    // ── What happens ─────────────────────────────────────────────────────────

    fn hand(&mut self, phase: &str, x: f64, y: f64) {
        if phase == "up" && self.change_monitor() {
            return;
        }
        let Some(pet) = &self.pet else { return };
        let ((x, y), is_fast) = (pet.on_the_body(x, y), pet.is_fast);
        match self.script.hand(phase, x, y) {
            // Resting, its next turn may be far away. On the move it will be here in no time.
            Ok(is_felt) if is_felt && !(is_fast && phase == "move") => self.live(false),
            Ok(_) => {}
            Err(error) => crate::log(&format!("hand: {error}")),
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Press(x, y) => self.hand("down", x, y),
            Event::Move(x, y) => self.hand("move", x, y),
            Event::Release => self.hand("up", 0.0, 0.0),
            Event::AskMenu => self.toggle_panel(true),
            // Only on Windows is the clock always by the corner where the menu opens on its own.
            Event::TrayClick => self.toggle_panel(!cfg!(windows)),
            // It comes twice.
            Event::TrayKey if self.panel.is_some() => {}
            Event::TrayKey => self.toggle_panel(false),
            Event::TrayMenu(x, y) => self.open_tray_menu((x, y)),
            Event::TrayChoice(order) => self.choose_in_tray(order),
            Event::TrayGone => {
                if let Some(tray) = &mut self.tray {
                    tray.appear();
                }
            }
            Event::Hotkey => self.toggle("shown"),
            Event::Screens => self.look_around(),
            Event::Theme => {
                if let Some(panel) = &mut self.panel {
                    panel.dress();
                }
                self.paint_panel(false);
            }
            Event::Resumed => {
                self.is_away = false;
                self.tell("away", json!(false));
                self.look_around();
            }
            Event::Order(order) => self.obey(&order),
            Event::Media => self.mind_media(),
            Event::Beat => {
                crate::trace(|| "beat".into());
                self.tell("beat", json!(true));
            }
            Event::Update => self.hear_updates(),
            Event::Chat => self.hear_chat(),
            Event::Quit => self.should_quit = true,
            Event::Panel(event) => self.handle_panel(event),
            Event::Color(color) => self.take_color(color),
        }
    }

    /// Does what is due and says how long there is until the next thing.
    fn turn(&mut self) -> Duration {
        while let Some(event) = platform::next_event() {
            self.handle(event);
        }
        let now = Instant::now();
        if now >= self.next_second {
            self.next_second = now + SECOND;
            self.feel();
            if self.pet.is_none() && self.config.is_on("shown") {
                if let Err(error) = self.come() {
                    crate::log(&format!("it cannot come out: {error}"));
                }
            }
        }
        let beat = self.epoch.elapsed().as_millis() % KEYS_MS;
        let mut next = self.next_second;
        if platform::has_keys() {
            // Just after the clock strikes, and never at any other time.
            if beat < 60 {
                let count = platform::take_keys();
                self.tell("keys", json!({ "n": count }));
            } else {
                next = next.min(now + Duration::from_millis((KEYS_MS - beat) as u64 + 5));
            }
        }
        if let Some((is_due, is_fast)) =
            self.pet.as_ref().filter(|pet| !pet.is_covered).map(|it| (now >= it.next, it.is_fast))
        {
            if is_due {
                self.live(is_fast);
                if is_fast {
                    platform::wait_for_display();
                }
            }
            next = self.pet.as_ref().map_or(next, |pet| next.min(pet.next));
        }
        if self.panel.is_some() {
            if now >= self.next_drawing {
                self.paint_panel(true);
            }
            next = next.min(self.next_drawing);
        }
        next.saturating_duration_since(Instant::now())
    }
}

/// The first time, unless an installer has already asked you, it puts itself among what starts with the
/// session. From then on that is up to you.
fn mind_startup(config: &mut Config) {
    if config.is_on("is_settled") {
        return platform::keep_up();
    }
    // It may be the first time only because it has lost its settings, and you had turned it off.
    if platform::is_turned_off() || platform::start_up(true) {
        config.set("is_settled", json!(true));
    }
}

pub use orders::{configure, order_in};

/// `turn` is the one of whoever is starting.
pub fn run(order: &str, turn: Option<Turn>) -> Fallible {
    let main = platform::prepare()?;
    // From now on the next one finds it.
    drop(turn);
    let mut app = App::new(Config::load(), main)?;
    platform::claim_hotkey(main);
    app.mind_version();
    app.paint_icon();
    mind_startup(&mut app.config);
    let (media, wake) = (app.media.clone(), platform::waker(main, Wake::Media));
    platform::watch_media(move |news| {
        if let Ok(mut it) = media.lock() {
            *it = news;
        }
        wake();
    });
    app.obey(order);
    while !app.should_quit {
        let rest = app.turn();
        platform::sleep(rest);
    }
    Ok(())
}
