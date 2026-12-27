//! Desk Buddy, on its own: for Windows 11 and for Linux. One thread and one loop: the system leaves its
//! messages in a queue, and the loop lets the pet live, looks around and answers to them. Between one thing
//! and the next, it sleeps. What each system does its own way is in platform/.
#![windows_subsystem = "windows"]
#![warn(clippy::undocumented_unsafe_blocks)]

mod app;
mod claude;
mod config;
mod drawing;
mod event;
mod geometry;
mod journal;
mod page;
mod panel;
mod pet;
mod platform;
mod playing;
mod release;
mod rhythm;
mod script;
mod selftest;
mod text;
mod theme;
mod updates;

use journal::{log, trace};
use std::path::Path;

/// Whatever goes wrong ends up in the log, so all it needs is to know how to say it.
type Fallible<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// What there is to know about it from a terminal, where there is one: on Windows it does not have any.
fn answer(question: &str) -> Option<String> {
    match question {
        "--version" | "-V" => Some(format!("desk-buddy {}", env!("CARGO_PKG_VERSION"))),
        "--help" | "-h" => Some(include_str!("../text/help.txt").trim_end().into()),
        _ => None,
    }
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if let Some(text) = words.first().and_then(|it| answer(it)) {
        return println!("{text}");
    }
    journal::mind_panics();
    let order = app::order_in(&words);
    let turn = platform::Turn::wait();
    let outcome = match (words.first().map(String::as_str), platform::running()) {
        (Some("selftest"), _) => selftest::run(Path::new(words.get(1).map_or(".", String::as_str))),
        // One is enough: a second one only passes on what it was told, unless it is a newer version. Told
        // nothing, it is you opening it again: there it is, with its menu.
        (_, Some(other)) if !platform::takes_over(other) => {
            let order = if order.is_empty() { "open" } else { &order };
            platform::pass_on(other, order)
                .then_some(())
                .ok_or_else(|| "the one that is running does not answer".into())
        }
        // There is nobody to say goodbye to.
        (Some("quit" | "hide"), _) => Ok(()),
        (Some("configure"), _) => app::configure(&words[1..]),
        _ => app::run(&order, turn),
    };
    if let Err(error) = outcome {
        log(&format!("stopped: {error}"));
        std::process::exit(1);
    }
}
