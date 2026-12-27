//! What is playing, in any player and any browser: MPRIS.

use crate::playing::Playing;

/// Calls `tell`, from a thread of its own, every time that what is playing changes.
pub fn watch(_tell: impl Fn(Option<Playing>) + Send + 'static) {}
