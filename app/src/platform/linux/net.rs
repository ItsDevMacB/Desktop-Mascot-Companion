//! Brings things from the Internet, with certificates of its own: not every system has them.

use crate::Fallible;

/// Asks for an address and passes on what comes, piece by piece. If it is sent somewhere else it goes there,
/// but never from a secure address to one that is not.
pub fn fetch(_address: &str, _take: &mut dyn FnMut(&[u8]) -> Fallible) -> Fallible {
    Err("there is no network yet".into())
}
