//! What happens around the pet, in the same words on every system. Each platform keeps them in a queue
//! until the loop takes them.

pub enum Event {
    /// The pointer over the patch that is grabbed, from its corner.
    Press(f64, f64),
    Move(f64, f64),
    Release,
    AskMenu,
    TrayClick,
    /// The same, with the keyboard.
    TrayKey,
    /// Where it was asked for: by the pointer or, with the keyboard, by the icon.
    TrayMenu(i32, i32),
    /// The one that was chosen in the menu of the icon, from one on, or zero.
    TrayChoice(usize),
    TrayGone,
    Hotkey,
    Screens,
    Theme,
    Resumed,
    Order(String),
    Media,
    Beat,
    Panel(PanelEvent),
    /// The one that was chosen in the dialog, as "#rrggbb", if any.
    Color(Option<String>),
    Quit,
}

pub enum PanelEvent {
    /// In pixels from the corner of the menu, or nothing if the pointer has left it.
    Move(Option<(i32, i32)>),
    Click,
    /// In notches, up being positive.
    Wheel(f32),
    Key(Key),
    Paint,
    /// Something else is in front now.
    Left,
}

/// The keys that the menu answers to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Escape,
    Next,
    Previous,
    PageUp,
    PageDown,
    Choose,
}
