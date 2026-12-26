//! The program itself: joins the pet, its senses and its menu, and says when each one has its turn.

use crate::claude::Claude;
use crate::config::Config;
use crate::ears::Ears;
use crate::media::{self, Playing};
use crate::others::Cover;
use crate::page::{any_trick, Action, Sight};
use crate::panel::Panel;
use crate::pet::{Pet, HELD, STANDING};
use crate::screen::{choose_output, icon, output_at_hand, outputs, Output};
use crate::script::Script;
use crate::senses::{self, Processor};
use crate::shell::{self, Event, PanelEvent, Role, Tray};
use crate::startup::{self, Turn};
use crate::text::Texts;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;

pub type Outcome = Result<(), Box<dyn std::error::Error>>;
type Media = Arc<Mutex<Option<Playing>>>;

const SECOND: Duration = Duration::from_secs(1);
/// The presses are told in batches, on the beat of the clock: that way they do not tell when each was.
const KEYS_MS: u128 = 500;
const DRAWING_MS: u64 = 83;
const HOT: f64 = 0.85;
/// An agent that says nothing for this long is taken for gone.
const SILENCE: Duration = Duration::from_secs(15 * 60);

struct App {
    config: Config,
    texts: Texts,
    epoch: Instant,
    main: HWND,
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
    agent: (String, Instant),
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
    fn new(config: Config, main: HWND) -> Result<Self, Box<dyn std::error::Error>> {
        let epoch = Instant::now();
        let output = choose_output(&[config.text("monitor"), config.text("home")])
            .ok_or("there is no monitor")?;
        let script = Script::new(clock_from(epoch))?;
        script.configure(&config, &output)?;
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
            agent: ("idle".into(), epoch),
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

    // ── Coming and going ─────────────────────────────────────────────────────

    /// Brings it out, with a script of its own from the start.
    fn come(&mut self) -> Outcome {
        self.script = Script::new(clock_from(self.epoch))?;
        self.script.configure(&self.config, &self.output)?;
        self.tell("quiet", json!(self.config.is_on("quiet")));
        self.tell("shown", json!(true));
        self.tell("away", json!(self.is_away));
        self.tell("media", json!(self.media_kind));
        self.tell("editing", json!(self.panel.is_some()));
        self.tell("agent", json!({ "state": self.agent.0 }));
        self.script.start_pet()?;
        self.make_windows()?;
        self.live(false);
        Ok(())
    }

    /// The windows of the pet, for its size and the scale of its monitor. Without them it comes out again, in
    /// a while, by itself.
    fn make_windows(&mut self) -> Outcome {
        self.pet = None;
        let is_covered = self.is_covered();
        self.pet = Some(Pet::new(&self.config, &self.output, is_covered)?);
        Ok(())
    }

    fn live(&mut self, is_frame: bool) {
        let Some(pet) = &mut self.pet else { return };
        let step = match self.script.step(is_frame) {
            Ok(step) => step,
            Err(error) => {
                // It should never happen. If it does, it starts over instead of freezing.
                crate::log(&format!("the pet stumbled: {error}"));
                self.pet = None;
                return;
            }
        };
        pet.follow(&step, &self.output, Instant::now());
        if self.doing != step.doing {
            crate::trace(|| {
                format!("doing {} at {:.0}, {:.0}", step.doing, step.grip.0, step.grip.1)
            });
            self.doing = step.doing;
        }
        if let Some(place) = self.script.new_place() {
            self.config.set("place", json!({ "x": place.x, "y": place.y }));
        }
        if !step.is_shown {
            self.pet = None;
        }
    }

    /// Something is not as it was: the settings or, if it `has_moved`, the screen it is on.
    fn reconfigure(&mut self, has_moved: bool, is_resized: bool) {
        let (script, config, output) = (&self.script, &self.config, &self.output);
        let done = match (&self.pet, has_moved) {
            (None, _) => script.configure(config, output),
            (Some(_), false) => script.reconfigure(config, output),
            (Some(_), true) => script.move_to(config, output),
        };
        if let Err(error) = done {
            crate::log(&format!("settings: {error}"));
        }
        if is_resized && self.pet.is_some() {
            if let Err(error) = self.make_windows() {
                crate::log(&format!("new size: {error}"));
            }
        }
        self.live(false);
    }

    /// Another monitor, another resolution or the taskbar somewhere else.
    fn look_around(&mut self) {
        let names = [self.config.text("monitor"), self.config.text("home"), &self.output.name];
        let Some(output) = choose_output(&names) else { return };
        if output == self.output {
            return;
        }
        let is_resized = output.scale != self.output.scale;
        self.output = output;
        self.reconfigure(true, is_resized);
        self.close_panel();
    }

    /// Dropped on another monitor, it stays there, unless you have chosen one for it. Says whether it has.
    fn change_monitor(&mut self) -> bool {
        if self.doing != HELD || !self.config.text("monitor").is_empty() {
            return false;
        }
        let Some(output) = output_at_hand().filter(|output| output.name != self.output.name) else {
            return false;
        };
        crate::trace(|| format!("to {}", output.name));
        let from = std::mem::replace(&mut self.output, output);
        self.config.set("home", json!(self.output.name));
        self.pet = None;
        let done = self.script.carry(&from, &self.output).map_err(Into::into);
        // Its windows are made again: the scale may be another one.
        if let Err(error) = done.and_then(|()| self.make_windows()) {
            crate::log(&format!("to another monitor: {error}"));
        }
        self.live(false);
        true
    }

    // ── Settings ─────────────────────────────────────────────────────────────

    fn set(&mut self, key: &str, value: Value) {
        if !self.config.set(key, value.clone()) {
            return;
        }
        if let Some(panel) = &mut self.panel {
            panel.redraw();
        }
        match key {
            "shown" => {
                if value == json!(true) && self.pet.is_none() {
                    if let Err(error) = self.come() {
                        crate::log(&format!("it cannot come out: {error}"));
                    }
                } else {
                    self.tell("shown", value);
                }
            }
            "quiet" => self.tell("quiet", value),
            "monitor" => self.look_around(),
            _ => self.reconfigure(false, key == "size"),
        }
        if key == "coat" {
            self.paint_icon();
        }
        if key == "follow_claude" && !self.config.is_on(key) && self.claude.state() != "idle" {
            self.claude.forget();
            self.hear_agent("idle", None);
        }
        self.mind_keys();
    }

    fn paint_icon(&mut self) {
        let side = shell::icon_side();
        // Its body is 36 units wide.
        let unit = side as f64 / 36.0;
        let height = (side + (24.0 * unit) as i32) / 2;
        let Some(drawing) = self.script.act(STANDING, Some(1), unit, side, height) else { return };
        match (icon(&drawing, side), &mut self.tray) {
            (Ok(new), Some(tray)) => tray.change(new),
            (Ok(new), None) => {
                self.tray = Some(Tray::new(self.main, new, self.texts.get("win.tip")));
            }
            (Err(error), _) => crate::log(&format!("it has no icon: {error}")),
        }
    }

    // ── Senses ───────────────────────────────────────────────────────────────

    /// Whether it is on the screen and may do as it likes: otherwise it has no use for what goes on.
    fn is_awake(&self) -> bool {
        self.pet.as_ref().is_some_and(|pet| !pet.is_covered)
            && self.config.is_on("shown")
            && !self.config.is_on("quiet")
    }

    /// It hears the keyboard only while it may and has a use for it.
    fn mind_keys(&mut self) {
        let wants = self.is_awake() && self.config.is_on("watch_typing");
        if wants != self.is_listening {
            self.is_listening = wants;
            senses::listen_to_keys(self.main, wants);
        }
    }

    fn hear_agent(&mut self, state: &str, seconds: Option<u64>) {
        const ECHO: Duration = Duration::from_secs(5);
        if !["working", "waiting", "done", "failed", "idle"].contains(&state) {
            return crate::log(&format!("agents are never {state}"));
        }
        if self.agent.0 != state || self.agent.1.elapsed() >= ECHO {
            crate::trace(|| format!("agent {state} {seconds:?}"));
            self.agent = (state.into(), Instant::now());
            let news = json!({ "state": state, "seconds": seconds });
            self.tell("agent", news);
        }
    }

    fn feel(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        let limit =
            Duration::from_secs(self.config.number("sleep_after").clamp(1, 600) as u64 * 60);
        let is_away = senses::idle() >= limit;
        if is_away != self.is_away {
            self.is_away = is_away;
            self.tell("away", json!(is_away));
        }
        if self.ticks % 2 == 0 && self.config.is_on("follow_claude") {
            if let Some(news) = self.claude.look() {
                self.hear_agent(news.state, news.seconds);
            }
        }
        let is_followed = self.config.is_on("follow_claude") && self.agent.0 == self.claude.state();
        if self.agent.0 != "idle" && !is_followed && self.agent.1.elapsed() > SILENCE {
            self.hear_agent("idle", None);
        }
        if self.ticks % 5 == 0 {
            // Windows does not always tell that the taskbar has moved.
            self.look_around();
            self.hot_looks = if self.processor.load() >= HOT { self.hot_looks + 1 } else { 0 };
            self.tell("hot", json!(self.hot_looks >= 3));
            self.feel_battery();
            match &mut self.tray {
                Some(tray) => tray.insist(),
                None => self.paint_icon(),
            }
        }
        self.mind_fullscreen();
        self.mind_keys();
        self.mind_ears();
    }

    fn feel_battery(&mut self) {
        let Some((is_weak, drains)) = senses::battery() else { return };
        self.tell("weak", json!(is_weak));
        if self.was_draining == Some(true) && !drains && !self.config.is_on("quiet") {
            // Somebody has just plugged the computer in.
            self.trick("charge");
        }
        self.was_draining = Some(drains);
    }

    /// Whether something in fullscreen takes up its monitor, and it has to make way for it.
    fn is_covered(&mut self) -> bool {
        !self.config.is_on("above_fullscreen") && self.cover.is_over(&self.output)
    }

    fn mind_fullscreen(&mut self) {
        let is_covered = self.is_covered();
        // Not over its own menus.
        let may_rise = self.panel.is_none() && self.tray_menus == 0;
        let Some(pet) = &mut self.pet else { return };
        pet.cover(is_covered);
        if !is_covered && may_rise && self.ticks % 5 == 0 {
            pet.raise();
        }
    }

    /// Something has started or stopped playing.
    fn mind_media(&mut self) {
        self.playing = self.media.lock().map(|it| it.clone()).unwrap_or_default();
        self.media_kind = self.playing.as_ref().and_then(|it| match self.script.kind_of(it) {
            Ok(kind) => Some(kind),
            Err(error) => {
                crate::log(&format!("music or video: {error}"));
                None
            }
        });
        crate::trace(|| format!("media {:?} {:?}", self.media_kind, self.playing));
        self.tell("media", json!(self.media_kind));
        self.mind_ears();
    }

    /// It listens to the music only while there is some and it is there to dance.
    fn mind_ears(&mut self) {
        let wants = self.is_awake() && self.media_kind.as_deref() == Some("music");
        self.ears.listen(wants, shell::waker(self.main, shell::BEAT_MESSAGE));
    }

    // ── Orders ───────────────────────────────────────────────────────────────

    fn trick(&self, name: &str) {
        if self.script.knows(name) {
            self.tell("ask", json!({ "name": name }));
        } else {
            crate::log(&format!("it does not know how to {name}"));
        }
    }

    fn toggle(&mut self, key: &str) {
        let is_on = self.config.is_on(key);
        self.set(key, json!(!is_on));
    }

    /// What comes from the command line: "trick cook", "agent working", "hide"…
    fn obey(&mut self, order: &str) {
        let (event, payload) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
        match event {
            "show" => self.set("shown", json!(true)),
            "hide" => self.set("shown", json!(false)),
            "toggle" => self.toggle("shown"),
            "quiet" if payload == "on" || payload == "off" => {
                self.set("quiet", json!(payload == "on"))
            }
            "quiet" => self.toggle("quiet"),
            "trick" => self.trick(payload),
            "agent" => self.hear_agent(payload, None),
            "menu" => self.toggle_panel(false),
            "quit" => self.should_quit = true,
            // How Windows starts it.
            "start" | "" => {}
            _ => crate::log(&format!("unknown order: {event}")),
        }
    }

    // ── Menu ─────────────────────────────────────────────────────────────────

    fn toggle_panel(&mut self, is_beside: bool) {
        const JUST_NOW: Duration = Duration::from_millis(300);
        // Clicking the icon with the menu open first takes the focus away from it, which closes it.
        if self.panel.is_some() || self.panel_closed.is_some_and(|at| at.elapsed() < JUST_NOW) {
            return self.close_panel();
        }
        let anchor = self.pet.as_ref().filter(|_| is_beside).map(|pet| pet.body);
        match Panel::open(&self.output, anchor) {
            Ok(panel) => {
                shell::give_role(panel.window, Role::Panel);
                self.panel = Some(panel);
                self.tell("editing", json!(true));
                self.paint_panel(false);
                if let Some(panel) = &self.panel {
                    panel.show();
                }
            }
            Err(error) => crate::log(&format!("the menu does not open: {error}")),
        }
    }

    /// Not while something of its own is open over it, which would go with it.
    fn close_panel(&mut self) {
        if self.panel.take_if(|panel| !panel.is_busy).is_some() {
            self.panel_closed = Some(Instant::now());
            self.tell("editing", json!(false));
        }
    }

    fn paint_panel(&mut self, is_new_frame: bool) {
        let Some(panel) = &mut self.panel else { return };
        let monitors: Vec<String> = outputs().into_iter().map(|it| it.name).collect();
        let sight = Sight {
            config: &self.config,
            texts: &self.texts,
            script: &self.script,
            monitors: &monitors,
            doing: &self.doing,
            title: self.playing.as_ref().map_or("", |it| &it.title),
            starts_up: startup::starts_up(),
        };
        let painted = panel.paint(&sight, is_new_frame);
        self.next_drawing = Instant::now() + Duration::from_millis(DRAWING_MS);
        if let Err(error) = painted {
            // Opening it again, it starts from scratch.
            crate::log(&format!("the menu cannot be painted: {error}"));
            self.close_panel();
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Tab(tab) => {
                if let Some(panel) = &mut self.panel {
                    panel.go_to(tab);
                }
            }
            Action::Trick(name) => self.trick(&name),
            Action::Surprise => {
                self.trick(any_trick(self.epoch.elapsed().subsec_nanos() as usize / 1000))
            }
            Action::Set(key, value) => self.set(&key, value),
            Action::Startup(is_on) => {
                startup::start_up(is_on);
            }
            Action::PickColor => {
                if let Some(panel) = &mut self.panel {
                    let current = self.config.text("coat");
                    panel.is_busy = shell::ask_color(self.main, panel.window, current);
                }
            }
        }
        self.paint_panel(false);
    }

    /// The colour dialog is over, with a colour or without one.
    fn take_color(&mut self, color: Option<String>) {
        if let Some(panel) = &mut self.panel {
            panel.is_busy = false;
            panel.show();
        }
        if let Some(color) = color {
            self.set("coat", json!(color));
        }
        self.paint_panel(false);
    }

    fn open_tray_menu(&mut self, at: (i32, i32)) {
        let item = |key: &str, is_on: bool| (self.texts.get(key).to_string(), is_on);
        let items = vec![
            item("win.open", false),
            item("panel.show", self.config.is_on("shown")),
            item("panel.quiet", self.config.is_on("quiet")),
            item("win.quit", false),
        ];
        if shell::ask_menu(self.main, at, items) {
            self.tray_menus += 1;
        }
    }

    /// In the order of the menu above.
    fn choose_in_tray(&mut self, number: usize) {
        self.tray_menus = self.tray_menus.saturating_sub(1);
        match number {
            1 => self.toggle_panel(false),
            2 => self.toggle("shown"),
            3 => self.toggle("quiet"),
            4 => self.should_quit = true,
            _ => {}
        }
    }

    // ── What happens ─────────────────────────────────────────────────────────

    fn hand(&mut self, phase: &str, x: f64, y: f64) {
        if phase == "up" && self.change_monitor() {
            return;
        }
        let Some(pet) = &self.pet else { return };
        let ((x, y), scale, is_fast) = (pet.on_the_patch(x, y), self.output.scale, pet.is_fast);
        match self.script.hand(phase, x / scale, y / scale) {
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
            Event::TrayClick => self.toggle_panel(false),
            // It comes twice.
            Event::TrayKey if self.panel.is_some() => {}
            Event::TrayKey => self.toggle_panel(false),
            Event::TrayMenu(x, y) => self.open_tray_menu((x, y)),
            Event::TrayChoice(number) => self.choose_in_tray(number),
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
            Event::Quit => self.should_quit = true,
            Event::Panel(event) => self.handle_panel(event),
            Event::Color(color) => self.take_color(color),
        }
    }

    fn handle_panel(&mut self, event: PanelEvent) {
        let Some(panel) = &mut self.panel else { return };
        let action = match event {
            PanelEvent::Left => return self.close_panel(),
            PanelEvent::Key(key) if key == VK_ESCAPE.0 => return self.close_panel(),
            PanelEvent::Move(at) => return panel.point(at),
            PanelEvent::Click => panel.click(),
            PanelEvent::Key(key) => panel.key(key, shell::is_shift_down()),
            PanelEvent::Wheel(notches) => {
                panel.wheel(notches);
                None
            }
            PanelEvent::Paint => None,
        };
        match action {
            Some(action) => self.act(action),
            None => self.paint_panel(false),
        }
    }

    /// Does what is due and says how long there is until the next thing.
    fn turn(&mut self) -> Duration {
        while let Some(event) = shell::next_event() {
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
        if senses::has_keys() {
            // Just after the clock strikes, and never at any other time.
            if beat < 60 {
                let count = senses::take_keys();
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
                    shell::wait_for_display();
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

/// The first time, it puts itself where it starts with Windows. From then on that is up to you, and all there
/// is to do is to keep that copy up to date: this may be a newer version.
fn mind_startup(config: &mut Config) {
    let is_first = !config.is_on("is_settled");
    // It may be the first time only because it has lost its settings, and you had turned it off.
    let wants = startup::starts_up() || (is_first && !startup::is_turned_off());
    let is_done = if wants { startup::start_up(true) } else { startup::keep_up() };
    if is_first && is_done {
        config.set("is_settled", json!(true));
    }
}

/// `turn` is the one of whoever is starting.
pub fn run(order: &str, turn: Option<Turn>) -> Outcome {
    let main = shell::prepare()?;
    // From now on the next one finds it.
    drop(turn);
    let mut app = App::new(Config::load(), main)?;
    shell::claim_hotkey(main);
    app.paint_icon();
    mind_startup(&mut app.config);
    let (media, wake) = (app.media.clone(), shell::waker(main, shell::MEDIA_MESSAGE));
    media::watch(move |news| {
        if let Ok(mut it) = media.lock() {
            *it = news;
        }
        wake();
    });
    app.obey(order);
    while !app.should_quit {
        let rest = app.turn();
        shell::sleep(rest);
    }
    Ok(())
}
