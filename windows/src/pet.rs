//! The pet on the screen: its drawing, and over its body the patch that you grab.

use crate::config::Config;
use crate::screen::{Layer, Output};
use crate::script::Step;
use crate::shell::{self, Role};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// On the move it follows the display, but no faster than this.
const FRAME: Duration = Duration::from_millis(14);
/// Body and sheet of the pet, in units, as in lib/pen.luau.
const BODY: (i32, i32) = (36, 24);
const SHEET: (i32, i32) = (120, 100);
/// What it says that it is doing while you have it in your hand, and when it has nothing to do.
pub const HELD: &str = "held";
pub const STANDING: &str = "stand";

/// How many pixels each one of its own takes, at 100 %.
fn unit_for(size: &str) -> i32 {
    match size {
        "small" => 2,
        "large" => 4,
        "huge" => 6,
        _ => 3,
    }
}

pub struct Pet {
    sheet: Layer,
    grip: Layer,
    /// When it has its next turn, and whether it is on the move.
    pub next: Instant,
    pub is_fast: bool,
    pub is_covered: bool,
    /// Where its body is.
    pub body: RECT,
}

impl Pet {
    pub fn new(config: &Config, output: &Output, is_covered: bool) -> windows::core::Result<Self> {
        let unit = unit_for(config.text("size")) as f64 * output.scale;
        let side = |units: i32| (units as f64 * unit).round() as i32;
        let grip = Layer::new(side(BODY.0), side(BODY.1), true)?;
        shell::give_role(grip.window, Role::Grip);
        let sheet = Layer::new(side(SHEET.0), side(SHEET.1), false)?;
        let (next, body) = (Instant::now(), RECT::default());
        Ok(Self { sheet, grip, next, is_fast: false, is_covered, body })
    }

    /// Puts on the screen what its script has just said.
    pub fn follow(&mut self, step: &Step, output: &Output, now: Instant) {
        let place = |(x, y): (f64, f64)| {
            let to = |at: f64, origin: i32| (at * output.scale).round() as i32 + origin;
            (to(x, output.bounds.left), to(y, output.bounds.top))
        };
        if let Some(drawing) = &step.drawing {
            self.sheet.paint(drawing);
        }
        let ((sx, sy), (gx, gy)) = (place(step.pet), place(step.grip));
        // Your hand takes it from one monitor to another. By itself it leaves this one, and that is all.
        let within = (step.doing != HELD).then_some(output.bounds);
        self.sheet.place(sx, sy, within);
        self.grip.place(gx, gy, within);
        self.show();
        let (width, height) = self.grip.size();
        self.body = RECT { left: gx, top: gy, right: gx + width, bottom: gy + height };
        self.is_fast = step.is_fast;
        let rest = Duration::from_secs_f64(step.interval.clamp(10.0, 2000.0) / 1000.0);
        self.next = now + if step.is_fast { FRAME } else { rest };
    }

    fn show(&mut self) {
        self.sheet.show(!self.is_covered);
        self.grip.show(!self.is_covered);
    }

    /// Makes way for something in fullscreen, or comes back.
    pub fn cover(&mut self, is_covered: bool) {
        if self.is_covered != is_covered {
            self.is_covered = is_covered;
            self.show();
        }
    }

    /// Above everything again: other windows that are always on top end up over it.
    pub fn raise(&self) {
        self.sheet.raise();
        self.grip.raise();
    }

    /// Where a point of the patch is, from the corner of all of it: part may be out of the monitor.
    pub fn on_the_patch(&self, x: f64, y: f64) -> (f64, f64) {
        let (left, top) = self.grip.skipped();
        (x + left as f64, y + top as f64)
    }
}
