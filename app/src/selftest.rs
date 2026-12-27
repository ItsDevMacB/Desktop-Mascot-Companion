//! `desk-buddy selftest FOLDER`: everything it can do, without showing it.

use crate::config::Config;
use crate::geometry::Output;
use crate::page::{acts, trips, Card, Sight, TABS};
use crate::panel::Panel;
use crate::pet::STANDING;
use crate::platform::{choose_output, prepare};
use crate::script::{Script, Step};
use crate::text::Texts;
use crate::Fallible;
use serde_json::{json, Value};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

/// A pet whose clock only moves when it is told to: what takes it a minute is over in no time.
struct Rehearsal {
    script: Script,
    clock: Rc<Cell<f64>>,
}

impl Rehearsal {
    /// In the seconds of its clock, how long it gets to begin something, and to be done with it.
    const BEGINNING: f64 = 2.0;
    const END: f64 = 90.0;

    /// One that is standing there, with nothing to do.
    fn new(config: &Config, output: &Output) -> Fallible<Self> {
        let clock = Rc::new(Cell::new(0.0));
        let hands = clock.clone();
        let script = Script::new(move || hands.get())?;
        script.configure(config, output)?;
        script.start_pet()?;
        let pet = Self { script, clock };
        pet.settle()?;
        Ok(pet)
    }

    /// Lets it live until something is so, with as many turns as the program would give it. Nothing if it
    /// takes longer than that.
    fn live(&self, seconds: f64, is_so: impl Fn(&Step) -> bool) -> Fallible<Option<Step>> {
        const FRAME_MS: f64 = 16.0;
        let end = self.clock.get() + seconds * 1000.0;
        let mut is_fast = false;
        while self.clock.get() < end {
            let step = self.script.step(is_fast)?;
            if is_so(&step) {
                return Ok(Some(step));
            }
            is_fast = step.is_fast;
            self.clock.set(self.clock.get() + if is_fast { FRAME_MS } else { step.interval });
        }
        Ok(None)
    }

    fn settle(&self) -> Fallible<Step> {
        let step = self.live(Self::END, |step| step.doing == STANDING)?;
        step.ok_or_else(|| "it never stops".into())
    }

    /// Asks for a trick and waits until it is at it. Trips go by other names.
    fn begin(&self, name: &str) -> Fallible {
        let is_trip = trips().any(|trip| trip == name);
        self.script.set("ask", &json!({ "name": name }))?;
        let is_at_it = |it: &Step| it.doing == name || (is_trip && it.doing != STANDING);
        let step = self.live(Self::BEGINNING, is_at_it)?;
        step.map(drop).ok_or_else(|| format!("asked for {name}, it does not do it").into())
    }
}

/// The settings to rehearse with: it does nothing on its own.
fn calm(more: Value) -> Config {
    let mut config = Config::with(json!({ "pace": "minimal", "roams": false }));
    config.change(more);
    config
}

/// Does everything it knows from beginning to end, and draws everything there is in its wardrobe.
fn rehearse(output: &Output) -> Fallible {
    let pet = Rehearsal::new(&calm(json!({})), output)?;
    for name in acts().chain(trips()) {
        if !pet.script.knows(name) {
            return Err(format!("it does not know how to {name}").into());
        }
        pet.begin(name)?;
        pet.settle()?;
    }
    for name in acts() {
        if pet.script.act(name, None, 1.0, 108, 56).is_none_or(|it| it.is_empty()) {
            return Err(format!("there is no picture of {name}").into());
        }
    }
    let (hats, glasses) = pet.script.names();
    if hats.is_empty() || glasses.is_empty() {
        return Err("it has nothing to wear".into());
    }
    let hats = hats.iter().map(|name| ("hat", name));
    for (kind, name) in hats.chain(glasses.iter().map(|name| ("glasses", name))) {
        if pet.script.portrait(kind, name, 1.0).is_none_or(|(it, ..)| it.is_empty()) {
            return Err(format!("there is no picture of the {kind} {name}").into());
        }
    }
    Ok(())
}

/// Rehearses, and leaves in `folder` a picture of the two ends of each tab of the menu.
pub fn run(folder: &Path) -> Fallible {
    std::fs::create_dir_all(folder)?;
    // It can do without a screen, as long as the menu can be painted.
    let output = match prepare() {
        Ok(_) => choose_output(&[]),
        Err(error) => {
            crate::log(&format!("rehearsing without a screen: {error}"));
            None
        }
    };
    let output = output.unwrap_or_else(Output::pretended);
    rehearse(&output)?;
    let (config, texts) = (calm(json!({})), Texts::load());
    let pet = Rehearsal::new(&config, &output)?;
    let monitors = [output.name.clone(), format!("{}2", output.name)];
    let mut sight = Sight {
        config: &config,
        texts: &texts,
        script: &pet.script,
        monitors: &monitors,
        doing: "cook",
        title: "",
        starts_up: true,
        card: Card::Nothing,
        update_note: "update.look",
    };
    let mut panel = Panel::open(&output, None)?;
    for (tab, (name, _)) in TABS.iter().enumerate() {
        panel.go_to(tab);
        for end in 0..2 {
            panel.paint(&sight, true)?;
            panel.save_picture(&folder.join(format!("{name}{end}.bmp")))?;
            panel.wheel(-100.0);
        }
    }
    for (name, card, doing) in cards() {
        panel.go_to(0);
        (sight.card, sight.doing) = (card, doing);
        for _ in 0..20 {
            panel.paint(&sight, true)?;
        }
        panel.save_picture(&folder.join(format!("{name}.bmp")))?;
    }
    Ok(())
}

/// Everything that the menu may say about versions, with what the pet does meanwhile.
fn cards() -> [(&'static str, Card, &'static str); 3] {
    let version = || "9.8.7".to_string();
    let notes = || vec!["It notices the Claude chat".into(), "It runs on any Linux".into()];
    [
        ("offer", Card::Offer { version: version(), notes: notes() }, "gift"),
        ("bringing", Card::Bringing { version: version(), done: 0.6 }, "unwrap"),
        ("fresh", Card::Fresh { version: version(), notes: notes() }, "reveal"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;

    const TASKBAR: i32 = 48;
    /// Its body, of medium size.
    const BODY: (f64, f64) = (108.0, 72.0);

    fn screen(name: &str, width: i32, height: i32) -> Output {
        let bounds = Rect { left: 0, top: 0, right: width, bottom: height };
        Output {
            name: name.into(),
            width: width as f64,
            height: height as f64,
            scale: 1.0,
            taskbar: TASKBAR as f64,
            bounds,
            work: Rect { bottom: height - TASKBAR, ..bounds },
        }
    }

    /// Picks it up and holds it still, that far from where it was.
    fn hold(pet: &Rehearsal, dx: f64, dy: f64) {
        pet.script.hand("down", 50.0, 30.0).unwrap();
        for i in 1..=60 {
            let done = f64::from(i.min(30)) / 30.0;
            pet.script.hand("move", 50.0 + dx * done, 30.0 + dy * done).unwrap();
            pet.live(0.016, |_| false).unwrap();
        }
    }

    #[test]
    fn does_everything_it_knows() {
        rehearse(&screen("one", 1920, 1080)).unwrap();
    }

    #[test]
    fn on_a_smaller_screen_it_ends_up_inside_whatever_it_was_doing() {
        let (config, small) = (calm(json!({})), screen("one", 800, 600));
        for name in ["run", "skate", "stroll", "cape", "umbrella", "balloon", "flip"] {
            let pet = Rehearsal::new(&config, &screen("one", 1920, 1080)).unwrap();
            pet.begin(name).unwrap();
            pet.script.move_to(&config, &small).unwrap();
            let (x, y) = pet.settle().unwrap().grip;
            assert!((0.0..=800.0 - BODY.0).contains(&x), "{name}: it is at {x}");
            assert_eq!(y, f64::from(600 - TASKBAR) - BODY.1, "{name}");
        }
    }

    #[test]
    fn dropped_on_another_monitor_it_stays_in_the_air_if_it_may() {
        for falls in [false, true] {
            let (here, there) = (screen("one", 1920, 1080), screen("two", 1920, 1080));
            let pet = Rehearsal::new(&calm(json!({ "falls": falls })), &here).unwrap();
            let (_, floor) = pet.settle().unwrap().pet;
            hold(&pet, -300.0, -400.0);
            // Its drawing: the patch that is grabbed stays where it was until it is let go.
            let (_, held) = pet.live(1.0, |_| true).unwrap().expect("it is there").pet;
            pet.script.carry(&here, &there).unwrap();
            let (_, left) = pet.settle().unwrap().pet;
            let expected = if falls { floor } else { held };
            assert!((left - expected).abs() <= 1.0, "from {held} to {left}, and not to {expected}");
        }
    }
}
