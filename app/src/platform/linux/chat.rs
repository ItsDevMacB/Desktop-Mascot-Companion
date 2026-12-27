//! The Claude chat. Here no program can see into the windows of others, unless you turn the accessibility of
//! the whole desktop on: there is no way to know whether it is answering, so it does not pretend to.

#[derive(Default)]
pub struct Chat;

impl Chat {
    /// Whether there is a way to know here.
    pub const CAN_SEE: bool = false;

    pub fn listen(&mut self, _wants: bool, _tell: impl Fn(Option<bool>) + Send + 'static) {}
}
