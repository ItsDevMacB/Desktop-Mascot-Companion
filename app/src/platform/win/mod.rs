//! Windows 11, straight over its API: no browser and no toolkit.

mod chat;
mod ears;
mod flyout;
mod folders;
mod install;
mod media;
mod net;
mod others;
mod paint;
mod processes;
mod screen;
mod senses;
mod shell;
mod startup;
mod toast;

pub use chat::Chat;
pub use ears::Ears;
pub use flyout::Flyout;
pub use folders::{language, log_folder, now, settings_folder};
pub use install::{download_folder, install, parcel, take_back};
pub use media::watch as watch_media;
pub use net::fetch;
pub use others::Cover;
pub use paint::{look, Brushes};
pub use processes::is_open;
pub use screen::{choose_output, output_at_hand, outputs, ratio, way, Puppet};
pub use senses::{battery, has_keys, idle, listen_to_keys, take_keys, Processor};
pub use shell::{
    claim_hotkey, next_event, notify, open, pass_on, prepare, running, sleep, wait_for_display,
    waker, Main, Tray,
};
pub use startup::{is_turned_off, keep_up, start_up, starts_up, takes_over, Turn};

/// A text as Windows wants it: in UTF-16 and with a zero at the end.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
