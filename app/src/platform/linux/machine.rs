//! The battery and the processor.

/// Whether it is about to run out, and whether it is being used up. Nothing without a battery.
pub fn battery() -> Option<(bool, bool)> {
    None
}

#[derive(Default)]
pub struct Processor;

impl Processor {
    /// How busy it has been since the last time that this was asked, from 0 to 1.
    pub fn load(&mut self) -> f64 {
        0.0
    }
}
