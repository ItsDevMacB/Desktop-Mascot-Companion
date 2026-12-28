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
    #[cfg_attr(not(windows), allow(dead_code))]
    TrayKey,
    /// Where it was asked for: by the pointer or, with the keyboard, by the icon.
    TrayMenu(i32, i32),
    /// The order of the one that was chosen in the menu of the icon, if any.
    TrayChoice(Option<&'static str>),
    TrayGone,
    Hotkey,
    Screens,
    Theme,
    Resumed,
    Order(String),
    Media,
    Beat,
    /// An errand of updates.rs has something to say.
    Update,
    /// The Claude chat has started or finished an answer, or has been opened or closed.
    Chat,
    Panel(PanelEvent),
    /// The one that was chosen in the dialog, as "#rrggbb", if any.
    #[cfg_attr(not(windows), allow(dead_code))]
    Color(Option<String>),
    Quit,
}

/// One line of the menu of the icon.
#[derive(Clone, PartialEq, Debug)]
pub struct TrayItem {
    pub order: &'static str,
    pub text: String,
    pub is_on: bool,
}

/// Something to say where the system says things. Each platform shows it its own way.
pub struct Notice {
    pub title: String,
    pub body: String,
    /// What it offers: an order, as in the command line, and what its button says. A click anywhere else
    /// opens the menu.
    pub offers: Vec<(&'static str, String)>,
}

pub enum PanelEvent {
    /// In pixels from the corner of the menu, or nothing if the pointer has left it.
    Move(Option<(i32, i32)>),
    Click,
    /// In notches, up being positive.
    Wheel(f32),
    Key(Key),
    #[cfg_attr(not(windows), allow(dead_code))]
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
