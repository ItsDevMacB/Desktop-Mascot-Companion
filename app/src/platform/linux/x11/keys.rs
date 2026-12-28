//! The keyboard: which key is which, those of the menu, and Ctrl + Alt + Shift + M.

use super::link::Link;
use crate::event::Key;
use crate::Fallible;
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::*;
use x11rb::protocol::ErrorKind;

/// See keysymdef.h.
const LETTER: [Keysym; 2] = [0x006D, 0x004D];
const NUM_LOCK: Keysym = 0xFF7F;

/// The one of the menu for a key, if it is any of them.
fn key_for(sym: Keysym, is_shift: bool) -> Option<Key> {
    Some(match sym {
        0xFF1B => Key::Escape,
        // Some keyboards have a different one for Shift + Tab.
        0xFE20 => Key::Previous,
        0xFF09 if is_shift => Key::Previous,
        0xFF51 | 0xFF52 => Key::Previous,
        0xFF09 | 0xFF53 | 0xFF54 => Key::Next,
        0xFF55 => Key::PageUp,
        0xFF56 => Key::PageDown,
        // Return, the one of the numbers and the space bar.
        0xFF0D | 0xFF8D | 0x0020 => Key::Choose,
        _ => return None,
    })
}

/// What each key means, as it is now.
#[derive(Default)]
struct Keymap {
    first: Keycode,
    per_key: usize,
    syms: Vec<Keysym>,
}

impl Keymap {
    fn load(link: &Link) -> Fallible<Self> {
        let (first, last) = (link.conn.setup().min_keycode, link.conn.setup().max_keycode);
        let count = last.saturating_sub(first).saturating_add(1);
        let it = link.conn.get_keyboard_mapping(first, count)?.reply()?;
        Ok(Self { first, per_key: it.keysyms_per_keycode.into(), syms: it.keysyms })
    }

    fn of(&self, code: Keycode) -> &[Keysym] {
        let at = usize::from(code.saturating_sub(self.first)) * self.per_key;
        self.syms.get(at..at + self.per_key).unwrap_or_default()
    }

    fn find(&self, wanted: &[Keysym]) -> Option<Keycode> {
        let codes = self.first..=Keycode::MAX;
        codes
            .take_while(|code| !self.of(*code).is_empty())
            .find(|code| self.of(*code).iter().any(|sym| wanted.contains(sym)))
    }
}

#[derive(Default)]
pub(super) struct Keyboard {
    keymap: Keymap,
    is_claimed: bool,
    hotkey: Option<Keycode>,
    /// When it was last let go. A key that is held down says that it is, again and again, at the very same
    /// time as it says that it is pressed.
    released: Option<Timestamp>,
}

impl Keyboard {
    pub fn load(link: &Link) -> Fallible<Self> {
        Ok(Self { keymap: Keymap::load(link)?, ..Self::default() })
    }

    /// The keyboard is another one, or speaks another language.
    pub fn reload(&mut self, link: &Link) -> Fallible {
        self.keymap = Keymap::load(link)?;
        if self.is_claimed {
            self.claim(link)?;
        }
        Ok(())
    }

    pub fn key(&self, event: &KeyPressEvent) -> Option<Key> {
        let sym = self.keymap.of(event.detail).first()?;
        key_for(*sym, event.state.contains(KeyButMask::SHIFT))
    }

    // ── The shortcut ─────────────────────────────────────────────────────────

    /// From now on it is told of it, whoever has the keyboard, and with Num Lock and Caps Lock on as well.
    pub fn claim(&mut self, link: &Link) -> Fallible {
        self.is_claimed = true;
        if let Some(old) = self.hotkey.take() {
            link.conn.ungrab_key(old, link.root, ModMask::ANY)?;
        }
        let code = self.keymap.find(&LETTER).ok_or("this keyboard has no M")?;
        let wanted = ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT;
        let (caps, num) = (ModMask::LOCK, self.num_lock(link)?);
        let how = GrabMode::ASYNC;
        for locks in [ModMask::from(0u16), caps, num, caps | num] {
            let asked = link.conn.grab_key(false, link.root, wanted | locks, code, how, how)?;
            match asked.check() {
                Err(ReplyError::X11Error(error)) if error.error_kind == ErrorKind::Access => {
                    return Err("another program has Ctrl + Alt + Shift + M".into());
                }
                done => done?,
            }
        }
        self.hotkey = Some(code);
        Ok(())
    }

    /// Which modifier it is changes from one keyboard to another.
    fn num_lock(&self, link: &Link) -> Fallible<ModMask> {
        let map = link.conn.get_modifier_mapping()?.reply()?;
        let per_one = usize::from(map.keycodes_per_modifier()).max(1);
        let has_it = |codes: &[Keycode]| {
            codes.iter().any(|it| *it != 0 && self.keymap.of(*it).contains(&NUM_LOCK))
        };
        let at = map.keycodes.chunks(per_one).position(has_it);
        Ok(at.map_or(ModMask::from(0u16), |bit| ModMask::from(1u16 << bit)))
    }

    /// Whether it is the shortcut, and not because it is still down.
    pub fn is_hotkey(&self, event: &KeyPressEvent) -> bool {
        self.hotkey == Some(event.detail) && self.released != Some(event.time)
    }

    pub fn release(&mut self, event: &KeyReleaseEvent) {
        if self.hotkey == Some(event.detail) {
            self.released = Some(event.time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_on_and_back() {
        assert_eq!(key_for(0xFF09, false), Some(Key::Next));
        assert_eq!(key_for(0xFF09, true), Some(Key::Previous));
        assert_eq!(key_for(0xFE20, true), Some(Key::Previous));
        assert_eq!(key_for(0x0061, false), None);
    }

    #[test]
    fn finds_a_letter_in_any_of_the_languages_of_a_key() {
        // The second one has a Cyrillic letter first.
        let syms = vec![0x61, 0x41, 0, 0, 0x6D8, 0x6F8, 0x6D, 0x4D];
        let keymap = Keymap { first: 8, per_key: 4, syms };
        assert_eq!(keymap.find(&LETTER), Some(9));
        assert_eq!(keymap.find(&[0x7A]), None);
        assert!(keymap.of(200).is_empty() && Keymap::default().of(8).is_empty());
    }

    #[test]
    fn a_shortcut_that_is_held_down_counts_once() {
        let mut keyboard = Keyboard { hotkey: Some(58), ..Keyboard::default() };
        let at = |time| KeyPressEvent { detail: 58, time, ..KeyPressEvent::default() };
        assert!(keyboard.is_hotkey(&at(100)));
        keyboard.release(&at(600));
        assert!(!keyboard.is_hotkey(&at(600)));
        assert!(keyboard.is_hotkey(&at(900)));
    }
}
