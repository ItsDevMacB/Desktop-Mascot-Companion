//! The pet on the screen: when it has its turn, and where it is.

use crate::config::Config;
use crate::geometry::{Output, Rect};
use crate::platform::Puppet;
use crate::script::Step;
use crate::Fallible;
use std::time::{Duration, Instant};

/// On the move it follows the display, but no faster than this.
const FRAME: Duration = Duration::from_millis(14);
/// Body and sheet of the pet, in units, as in lib/pen.luau.
const BODY: (f64, f64) = (36.0, 24.0);
const SHEET: (f64, f64) = (120.0, 100.0);
/// What it says that it is doing while you have it in your hand, and when it has nothing to do.
pub const HELD: &str = "held";
pub const STANDING: &str = "stand";

/// How many pixels each one of its own takes, at 100 %.
fn unit_for(size: &str) -> f64 {
    match size {
        "small" => 2.0,
        "large" => 4.0,
        "huge" => 6.0,
        _ => 3.0,
    }
}

pub struct Pet {
    puppet: Puppet,
    /// When it has its next turn, and whether it is on the move.
    pub next: Instant,
    pub is_fast: bool,
    pub is_covered: bool,
}

impl Pet {
    pub fn new(config: &Config, output: &Output, is_covered: bool) -> Fallible<Self> {
        let unit = unit_for(config.text("size"));
        let of = |(width, height): (f64, f64)| (width * unit, height * unit);
        let mut puppet = Puppet::new(output, of(SHEET), of(BODY))?;
        puppet.rise(config.is_on("above_fullscreen"));
        Ok(Self { puppet, next: Instant::now(), is_fast: false, is_covered })
    }

    /// Puts on the screen what its script has just said.
    pub fn follow(&mut self, step: &Step, now: Instant) {
        if let Some(drawing) = &step.drawing {
            self.puppet.paint(drawing);
        }
        // Your hand takes it from one monitor to another. By itself it leaves this one, and that is all.
        self.puppet.place(step.pet, step.grip, step.doing == HELD);
        self.puppet.show(!self.is_covered);
        self.is_fast = step.is_fast;
        let rest = Duration::from_secs_f64(step.interval.clamp(10.0, 2000.0) / 1000.0);
        self.next = now + if step.is_fast { FRAME } else { rest };
    }

    /// Makes way for something in fullscreen, or comes back.
    pub fn cover(&mut self, is_covered: bool) {
        if self.is_covered != is_covered {
            self.is_covered = is_covered;
            self.puppet.show(!is_covered);
        }
    }

    /// Whether it goes over what is in fullscreen as well, where that is up to the system.
    pub fn rise(&mut self, is_above_all: bool) {
        self.puppet.rise(is_above_all);
    }

    /// Above everything again: other windows that are always on top end up over it.
    pub fn raise(&mut self) {
        self.puppet.raise();
    }

    /// From where the pointer is, as its events say, to where that is from the corner of its body.
    pub fn on_the_body(&self, x: f64, y: f64) -> (f64, f64) {
        self.puppet.on_the_patch(x, y)
    }

    /// Where its body is.
    pub fn body(&self) -> Rect {
        self.puppet.body()
    }
}
