//! Linux, whatever its distribution and its desktop: nothing here belongs to any of them. It speaks to the
//! compositor, or to X11, to D-Bus and to the sound server by itself, so the program is a single file that
//! needs nothing else.

/// What the desktop knows it by: the name of its .desktop file, of its icon and of its windows.
const APP_ID: &str = "io.github.itsdevmacb.DeskBuddy";

mod bus;
mod chat;
mod desk;
mod ears;
mod folders;
mod install;
mod keys;
mod look;
mod machine;
mod media;
mod net;
mod notices;
mod only;
mod paint;
mod processes;
mod rest;
mod screen;
mod startup;
mod tray;
mod wayland;
mod x11;

pub use chat::Chat;
pub use desk::{next_event, prepare, sleep, wait_for_display, waker, Main};
pub use ears::Ears;
pub use folders::{language, log_folder, now, settings_folder};
pub use install::{download_folder, install, parcel, take_back};
pub use keys::{has_keys, listen_to_keys, take_keys};
pub use look::look;
pub use machine::{battery, Processor};
pub use media::watch as watch_media;
pub use net::fetch;
pub use notices::{notify, open};
pub use only::{pass_on, running, takes_over, Turn};
pub use paint::Brushes;
pub use processes::is_open;
pub use rest::idle;
pub use screen::{
    choose_output, claim_hotkey, output_at_hand, outputs, ratio, way, Cover, Flyout, Puppet,
};
pub use startup::{is_turned_off, keep_up, start_up, starts_up};
pub use tray::Tray;
