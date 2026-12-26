//! The program itself: joins the pet, its senses and its menu, and says when each one has its turn.

use crate::config::Config;
use crate::panel::{all_tricks, any_trick, Action, Panel, Sight};
use crate::screen::{choose_output, icon, is_covered, outputs, Layer, Output};
use crate::script::{Script, Step};
use crate::senses::{self, Claude, Processor};
use crate::shell::{self, Event, Role, Tray};
use crate::text::Texts;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_ESCAPE, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

type Outcome = Result<(), Box<dyn std::error::Error>>;
type Media = Arc<Mutex<Option<(&'static str, String)>>>;

const SECOND: Duration = Duration::from_secs(1);
/// On the move it follows the display, but no faster than this.
const FRAME: Duration = Duration::from_millis(14);
/// The presses are told in batches, on the beat of the clock: that way they do not tell when each was.
const KEYS_MS: u128 = 500;
const DRAWING_MS: u64 = 83;
/// Body and sheet of the pet, in units, as in lib/pen.luau.
const BODY: (i32, i32) = (36, 24);
const SHEET: (i32, i32) = (120, 100);
const HOT: f64 = 0.85;
/// An agent that says nothing for this long is taken for gone.
const SILENCE: Duration = Duration::from_secs(15 * 60);

fn unit_for(size: &str) -> i32 {
    match size {
        "small" => 2,
        "large" => 4,
        "huge" => 6,
        _ => 3,
    }
}

/// The pet on the screen: its script and its two windows.
struct Pet {
    sheet: Layer,
    grip: Layer,
    next: Instant,
    is_fast: bool,
    is_covered: bool,
    body: RECT,
}

impl Pet {
    fn new(config: &Config, output: &Output) -> windows::core::Result<Self> {
        let unit = unit_for(config.text("size")) as f64 * output.scale;
        let side = |units: i32| (units as f64 * unit).round() as i32;
        let grip = Layer::new(side(BODY.0), side(BODY.1), true)?;
        shell::give_role(grip.window, Role::Grip);
        let sheet = Layer::new(side(SHEET.0), side(SHEET.1), false)?;
        Ok(Self { sheet, grip, next: Instant::now(), is_fast: false, is_covered: false, body: RECT::default() })
    }

    fn follow(&mut self, step: &Step, output: &Output, now: Instant) {
        let place = |(x, y): (f64, f64)| {
            let to = |at: f64, origin: i32| (at * output.scale).round() as i32 + origin;
            (to(x, output.bounds.left), to(y, output.bounds.top))
        };
        if let Some(drawing) = &step.drawing {
            self.sheet.paint(drawing);
        }
        let ((sx, sy), (gx, gy)) = (place(step.pet), place(step.grip));
        self.sheet.place(sx, sy);
        self.grip.place(gx, gy);
        self.sheet.show(!self.is_covered);
        self.grip.show(!self.is_covered);
        self.body = RECT { left: gx, top: gy, right: gx + 1, bottom: gy + 1 };
        self.is_fast = step.is_fast;
        self.next = now + if step.is_fast { FRAME } else { Duration::from_secs_f64(step.interval.clamp(10.0, 2000.0) / 1000.0) };
    }
}

struct App {
    config: Config,
    texts: Texts,
    epoch: Instant,
    main: HWND,
    output: Output,
    script: Script,
    pet: Option<Pet>,
    panel: Option<Panel>,
    panel_closed: Instant,
    tray: Option<Tray>,
    doing: String,
    media: Media,
    playing: Option<(&'static str, String)>,
    is_playing_told: bool,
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

impl App {
    fn new(config: Config, main: HWND) -> Result<Self, Box<dyn std::error::Error>> {
        let epoch = Instant::now();
        let output = choose_output(config.text("monitor"), "").ok_or("there is no monitor")?;
        let script = Script::new(epoch)?;
        script.configure(&config, &output)?;
        Ok(Self {
            config,
            texts: Texts::load(),
            epoch,
            main,
            output,
            script,
            pet: None,
            panel: None,
            panel_closed: epoch,
            tray: None,
            doing: "stand".into(),
            media: Media::default(),
            playing: None,
            is_playing_told: false,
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
        self.script = Script::new(self.epoch)?;
        self.script.configure(&self.config, &self.output)?;
        self.tell("quiet", json!(self.config.is_on("quiet")));
        self.tell("shown", json!(true));
        self.tell("away", json!(self.is_away));
        self.tell("media", json!(self.playing.as_ref().map(|it| it.0)));
        self.tell("editing", json!(self.panel.is_some()));
        self.tell("agent", json!({ "state": self.agent.0 }));
        self.script.start_pet()?;
        self.pet = Some(Pet::new(&self.config, &self.output)?);
        self.live(false);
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
        self.doing = step.doing;
        if let Some(place) = self.script.new_place() {
            self.config.set("place", json!({ "x": place.x, "y": place.y }));
        }
        if !step.is_shown {
            self.pet = None;
        }
    }

    fn reconfigure(&mut self, is_resized: bool) {
        let done = self.script.configure(&self.config, &self.output).and_then(|()| {
            if self.pet.is_some() { self.script.reconfigured() } else { Ok(()) }
        });
        if let Err(error) = done {
            crate::log(&format!("settings: {error}"));
        }
        if is_resized && self.pet.is_some() {
            match Pet::new(&self.config, &self.output) {
                Ok(pet) => self.pet = Some(pet),
                Err(error) => crate::log(&format!("new size: {error}")),
            }
        }
        self.live(false);
    }

    /// Another monitor, another resolution or the taskbar somewhere else.
    fn look_around(&mut self) {
        let Some(output) = choose_output(self.config.text("monitor"), &self.output.name) else { return };
        if output == self.output {
            return;
        }
        let is_resized = output.scale != self.output.scale;
        self.output = output;
        self.reconfigure(is_resized);
        if self.pet.is_some() {
            let _ = self.script.moved();
        }
        self.panel = None;
        self.tell("editing", json!(false));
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
            _ => self.reconfigure(key == "size"),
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
        let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        // Its body is 36 units wide.
        let unit = side as f64 / 36.0;
        let height = (side + (24.0 * unit) as i32) / 2;
        let Some(drawing) = self.script.act("stand", Some(1), unit, side, height) else { return };
        let Ok(new) = icon(&drawing, side) else { return };
        match &mut self.tray {
            Some(tray) => tray.change(new),
            None => self.tray = Some(Tray::new(self.main, new, self.texts.get("win.tip"))),
        }
    }

    // ── Senses ───────────────────────────────────────────────────────────────

    /// It hears the keyboard only while it may and has a use for it.
    fn mind_keys(&mut self) {
        let wants = self.config.is_on("watch_typing") && self.config.is_on("shown") && !self.config.is_on("quiet");
        if wants != self.is_listening {
            self.is_listening = wants;
            senses::listen_to_keys(self.main, wants);
        }
    }

    fn hear_agent(&mut self, state: &str, seconds: Option<u64>) {
        const ECHO: Duration = Duration::from_secs(5);
        let is_echo = self.agent.0 == state && self.agent.1.elapsed() < ECHO;
        if !is_echo && ["working", "waiting", "done", "failed", "idle"].contains(&state) {
            self.agent = (state.into(), Instant::now());
            let news = json!({ "state": state, "seconds": seconds });
            self.tell("agent", news);
        }
    }

    fn feel(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        self.mind_keys();
        let limit = Duration::from_secs(self.config.number("sleep_after").clamp(1, 600) as u64 * 60);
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
            self.hot_looks = if self.processor.load() >= HOT { self.hot_looks + 1 } else { 0 };
            self.tell("hot", json!(self.hot_looks >= 3));
            self.feel_battery();
        }
        self.mind_fullscreen();
        self.listen();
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

    fn mind_fullscreen(&mut self) {
        let is_hidden = !self.config.is_on("above_fullscreen") && is_covered(&self.output);
        let is_raised = self.ticks % 5 == 0;
        if let Some(pet) = &mut self.pet {
            if pet.is_covered != is_hidden {
                pet.is_covered = is_hidden;
                pet.sheet.show(!is_hidden);
                pet.grip.show(!is_hidden);
            } else if is_raised && !is_hidden {
                pet.sheet.raise();
                pet.grip.raise();
            }
        }
    }

    fn listen(&mut self) {
        let news = self.media.lock().map(|it| it.clone()).unwrap_or_default();
        if news != self.playing || !self.is_playing_told {
            self.is_playing_told = true;
            self.playing = news;
            self.tell("media", json!(self.playing.as_ref().map(|it| it.0)));
        }
    }

    // ── Orders ───────────────────────────────────────────────────────────────

    fn trick(&self, name: &str) {
        if self.script.knows(name) {
            self.tell("ask", json!({ "name": name }));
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
            "quiet" if payload == "on" || payload == "off" => self.set("quiet", json!(payload == "on")),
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
        // Clicking the icon with the menu open first takes the focus away from it, which closes it.
        if self.panel.is_some() || self.panel_closed.elapsed() < Duration::from_millis(300) {
            return self.close_panel();
        }
        let anchor = self.pet.as_ref().filter(|_| is_beside).map(|pet| {
            let unit = unit_for(self.config.text("size")) as f64 * self.output.scale;
            let (w, h) = ((BODY.0 as f64 * unit) as i32, (BODY.1 as f64 * unit) as i32);
            RECT { right: pet.body.left + w, bottom: pet.body.top + h, ..pet.body }
        });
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

    fn close_panel(&mut self) {
        if self.panel.take().is_some() {
            self.panel_closed = Instant::now();
            self.tell("editing", json!(false));
        }
    }

    fn paint_panel(&mut self, is_new_frame: bool) {
        let monitors: Vec<String> = outputs().into_iter().map(|it| it.name).collect();
        let sight = Sight {
            config: &self.config,
            texts: &self.texts,
            script: &self.script,
            monitors: &monitors,
            doing: &self.doing,
            title: self.playing.as_ref().map_or("", |it| &it.1),
            starts_up: shell::starts_up(),
        };
        if let Some(panel) = &mut self.panel {
            if let Err(error) = panel.paint(&sight, is_new_frame) {
                crate::log(&format!("the menu cannot be painted: {error}"));
            }
        }
        self.next_drawing = Instant::now() + Duration::from_millis(DRAWING_MS);
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Tab(tab) => {
                if let Some(panel) = &mut self.panel {
                    panel.go_to(tab);
                }
            }
            Action::Trick(name) => self.trick(&name),
            Action::Surprise => self.trick(any_trick(self.epoch.elapsed().subsec_nanos() as usize / 1000)),
            Action::Set(key, value) => self.set(&key, value),
            Action::Startup(is_on) => shell::start_up(is_on),
            Action::PickColor => {
                let Some(window) = self.panel.as_mut().map(|panel| {
                    panel.is_busy = true;
                    panel.window
                }) else {
                    return;
                };
                let color = shell::pick_color(window, self.config.text("coat"));
                if let Some(color) = color {
                    self.set("coat", json!(color));
                }
            }
        }
        self.paint_panel(false);
    }

    fn tray_menu(&mut self) {
        let (is_shown, is_quiet) = (self.config.is_on("shown"), self.config.is_on("quiet"));
        let chosen = self.tray.as_ref().and_then(|tray| {
            tray.menu(&[
                (self.texts.get("win.open"), false),
                (self.texts.get("panel.show"), is_shown),
                (self.texts.get("panel.quiet"), is_quiet),
                (self.texts.get("win.quit"), false),
            ])
        });
        match chosen {
            Some(0) => self.toggle_panel(false),
            Some(1) => self.toggle("shown"),
            Some(2) => self.toggle("quiet"),
            Some(3) => self.should_quit = true,
            _ => {}
        }
    }

    // ── What happens ─────────────────────────────────────────────────────────

    fn hand(&mut self, phase: &str, x: f64, y: f64) {
        if self.pet.is_none() {
            return;
        }
        let scale = self.output.scale;
        if let Err(error) = self.script.hand(phase, x / scale, y / scale) {
            crate::log(&format!("hand: {error}"));
        }
        if phase != "move" {
            self.live(false);
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Press(x, y) => self.hand("down", x, y),
            Event::Move(x, y) => self.hand("move", x, y),
            Event::Release => self.hand("up", 0.0, 0.0),
            Event::AskMenu => self.toggle_panel(true),
            Event::TrayClick => self.toggle_panel(false),
            Event::TrayMenu => self.tray_menu(),
            Event::TrayGone => {
                if let Some(tray) = &self.tray {
                    tray.appear();
                }
            }
            Event::Hotkey => self.toggle("shown"),
            Event::Screens => self.look_around(),
            Event::Theme | Event::PanelPaint => self.paint_panel(false),
            Event::Resumed => {
                self.is_away = false;
                self.tell("away", json!(false));
                self.look_around();
            }
            Event::Order(order) => self.obey(&order),
            Event::Media => self.listen(),
            Event::Quit => self.should_quit = true,
            Event::PanelMove(at) => {
                if let Some(panel) = &mut self.panel {
                    panel.point(at);
                }
            }
            Event::PanelClick => {
                if let Some(action) = self.panel.as_mut().and_then(Panel::click) {
                    self.act(action);
                }
            }
            Event::PanelWheel(notches) => {
                if let Some(panel) = &mut self.panel {
                    panel.wheel(notches);
                }
                self.paint_panel(false);
            }
            Event::PanelKey(key) if key == VK_ESCAPE.0 => self.close_panel(),
            Event::PanelKey(key) => {
                let is_shifted = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                match self.panel.as_mut().and_then(|panel| panel.key(key, is_shifted)) {
                    Some(action) => self.act(action),
                    None => self.paint_panel(false),
                }
            }
            Event::PanelLeft => match &mut self.panel {
                // The colour dialog has just been over it.
                Some(panel) if panel.is_busy => {
                    panel.is_busy = false;
                    panel.show();
                }
                _ => self.close_panel(),
            },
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
        if let Some((is_due, is_fast)) = self.pet.as_ref().filter(|pet| !pet.is_covered).map(|it| (now >= it.next, it.is_fast)) {
            if is_due {
                self.live(is_fast);
                if is_fast {
                    // Together with the display, so that it moves smoothly.
                    let _ = unsafe { DwmFlush() };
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

fn prepare() -> Result<HWND, Box<dyn std::error::Error>> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    shell::register()?;
    Ok(shell::main_window()?)
}

pub fn run(order: &str) -> Outcome {
    let main = prepare()?;
    let mut app = App::new(Config::load(), main)?;
    shell::claim_hotkey(main);
    app.paint_icon();
    if !app.config.is_on("is_settled") {
        // The first time. From then on it is up to the switch in the menu.
        shell::start_up(true);
        app.config.set("is_settled", json!(true));
    } else if shell::starts_up() {
        // It may be a newer version.
        shell::start_up(true);
    }
    let (media, window) = (app.media.clone(), main.0 as isize);
    senses::watch_media(move |news| {
        if let Ok(mut it) = media.lock() {
            *it = news;
        }
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), shell::MEDIA_MESSAGE, WPARAM(0), LPARAM(0)) };
    });
    app.obey(order);
    let mut message = MSG::default();
    while !app.should_quit {
        let rest = app.turn().as_millis().min(1000) as u32;
        unsafe {
            MsgWaitForMultipleObjectsEx(None, rest, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    Ok(())
}

/// Everything it can do, without showing it: every act and trip to its end, and a picture of each tab of
/// the menu, which is left in `folder`.
pub fn selftest(folder: &Path) -> Outcome {
    let main = prepare()?;
    std::fs::create_dir_all(folder)?;
    let output = choose_output("", "").ok_or("there is no monitor")?;
    let mut app = App::new(Config::load(), main)?;
    for name in all_tricks() {
        if !app.script.knows(name) {
            return Err(format!("it does not know how to {name}").into());
        }
    }
    let script = Script::new(app.epoch)?;
    script.configure(&app.config, &output)?;
    script.start_pet()?;
    for name in all_tricks() {
        script.set("ask", &json!({ "name": name }))?;
        for _ in 0..20 {
            script.step(true)?;
        }
    }
    let mut panel = Panel::open(&output, None)?;
    for (tab, name) in ["play", "look", "habits"].iter().enumerate() {
        panel.go_to(tab);
        for part in 0..2 {
            let monitors = vec![r"\\.\DISPLAY1".to_string(), r"\\.\DISPLAY2".to_string()];
            let sight = Sight {
                config: &app.config, texts: &app.texts, script: &app.script, monitors: &monitors, doing: "cook", title: "",
                starts_up: true,
            };
            panel.paint(&sight, true)?;
            panel.save_picture(&folder.join(format!("{name}{part}.bmp")))?;
            panel.wheel(-100.0);
        }
    }
    app.should_quit = true;
    Ok(())
}
