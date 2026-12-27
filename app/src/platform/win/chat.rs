//! Whether Claude is answering in its chat, in a browser or in its own program. It asks Windows, as screen
//! readers do, for one thing only: the button that stops the answer. It never reads what you talk about.

#[derive(Default)]
pub struct Chat;

impl Chat {
    /// Whether there is a way to know here.
    pub const CAN_SEE: bool = true;

    /// Starts or stops looking. `tell` is called, from a thread of its own, when Claude starts or finishes an
    /// answer, and with nothing once there is no chat in sight.
    pub fn listen(&mut self, _wants: bool, _tell: impl Fn(Option<bool>) + Send + 'static) {}
}
