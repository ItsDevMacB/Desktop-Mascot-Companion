//! Coming, going and moving from one monitor to another.

use super::*;

impl App {
    /// Brings it out, with a script of its own from the start.
    pub(super) fn come(&mut self) -> Fallible {
        self.script = Script::new(clock_from(self.epoch))?;
        self.script.configure(&self.config, &self.output)?;
        self.tell("quiet", json!(self.config.is_on("quiet")));
        self.tell("shown", json!(true));
        self.tell("away", json!(self.is_away));
        self.tell("media", json!(self.media_kind));
        self.tell("editing", json!(self.panel.is_some()));
        self.tell("agent", json!({ "state": self.agent.0 }));
        let news = self.news_for_pet();
        self.tell("update", news);
        self.script.start_pet()?;
        self.make_windows()?;
        self.live(false);
        Ok(())
    }

    /// The windows of the pet, for its size and the scale of its monitor. Without them it comes out again, in
    /// a while, by itself.
    pub(super) fn make_windows(&mut self) -> Fallible {
        self.pet = None;
        let is_covered = self.is_covered();
        self.pet = Some(Pet::new(&self.config, &self.output, is_covered)?);
        Ok(())
    }

    pub(super) fn live(&mut self, is_frame: bool) {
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
        let wants_menu = self.script.wants_menu();
        if !step.is_shown {
            self.pet = None;
        }
        if wants_menu && self.panel.is_none() {
            self.toggle_panel(true);
        }
    }

    /// Something is not as it was: the settings or, if it `has_moved`, the screen it is on.
    pub(super) fn reconfigure(&mut self, has_moved: bool, is_resized: bool) {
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
    pub(super) fn look_around(&mut self) {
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
    pub(super) fn change_monitor(&mut self) -> bool {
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
}
