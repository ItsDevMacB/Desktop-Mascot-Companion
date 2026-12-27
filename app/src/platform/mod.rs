//! Everything that is done differently on each system, behind the same names. The rest of the program
//! does not know which one it is on.
//!
//! What a platform has to have:
//!
//! - `Main`: whatever it takes to wake the loop up from any thread. It can be copied.
//! - `prepare() -> Fallible<Main>`: whatever has to be done before anything else.
//! - `next_event()`, `sleep(rest)`, `wait_for_display()`: the queue of what happens, sleeping until there is
//!   more or time is up, and waiting for the display to be done with the picture before.
//! - `waker(main, Wake)`: what another thread calls to leave a piece of news in the queue.
//! - `outputs()`, `choose_output(names)`, `output_at_hand()`: monitors.
//! - `way(from, to)`, `ratio(from, to)`: from a place on a monitor to the same one, as another one sees it.
//! - `Puppet`: the pet on the screen: its picture, and the patch over its body, which is what you grab.
//! - `Picture`, `Flyout`, `Brushes`: the menu: its pixels, its window, and what paints on it.
//! - `Tray`: the icon by the clock, with its menu. Some systems have none.
//! - `notify(main, notice)`, `open(page)`: something said where the system says things, and a page in the
//!   browser of the user. What you answer comes back as an order.
//! - `look()`, `language()`, `now()`, `settings_folder()`, `log_folder()`: what the system says.
//! - `idle()`, `listen_to_keys()`, `has_keys()`, `take_keys()`, `battery()`, `Processor`, `Cover`, `Ears`,
//!   `Chat`, `watch_media()`, `is_open()`: senses.
//! - `fetch(address, take)`, `download_folder()`, `parcel()`, `install(file)`: new versions: gets something
//!   from the Internet piece by piece, where to leave it, what the file of this system is called in
//!   latest.json, if it is up to this program to bring it, and putting it in the place of this one.
//! - `take_back()`: the new version never came: leaves everything as it was.
//! - `running()`, `pass_on()`, `takes_over()`, `Turn`, `starts_up()`, `start_up()`, `keep_up()`,
//!   `is_turned_off()`: starting, one at a time.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
pub use win::*;

/// What another thread wakes the loop up for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wake {
    Media,
    Beat,
    /// An errand of updates.rs has something to say.
    Update,
    /// The Claude chat has started or finished an answer, or has been opened or closed.
    Chat,
}
