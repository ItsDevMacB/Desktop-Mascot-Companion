//! Listens to what the computer plays, to dance to its beat. It never hears the microphone, only listens
//! while there is something to dance to, and keeps nothing of what it hears: see rhythm.rs.

#[derive(Default)]
pub struct Ears;

impl Ears {
    /// Starts or stops listening. `tell` is called, on another thread, at every beat.
    pub fn listen(&mut self, _wants: bool, _tell: impl Fn() + Send + 'static) {}
}
