//! Desk Buddy for Windows 11. One thread and one loop: Windows leaves its messages in a queue, and the
//! loop lets the pet live, looks around and answers to them. Between one thing and the next, it sleeps.
#![windows_subsystem = "windows"]
#![warn(clippy::undocumented_unsafe_blocks)]

mod app;
mod claude;
mod config;
mod ears;
mod journal;
mod media;
mod others;
mod page;
mod paint;
mod panel;
mod pet;
mod rhythm;
mod screen;
mod script;
mod selftest;
mod senses;
mod shell;
mod startup;
mod text;

use journal::{log, trace};
use std::path::Path;

fn main() {
    journal::mind_panics();
    let words: Vec<String> = std::env::args().skip(1).collect();
    let order = words.join(" ");
    let turn = startup::Turn::wait();
    let outcome = match (words.first().map(String::as_str), shell::running()) {
        (Some("selftest"), _) => selftest::run(Path::new(words.get(1).map_or(".", String::as_str))),
        // One is enough: a second one only passes on what it was told, unless it is a newer version.
        (_, Some(other)) if !startup::takes_over(other) => shell::pass_on(other, &order)
            .then_some(())
            .ok_or_else(|| "the one that is running does not answer".into()),
        _ => app::run(&order, turn),
    };
    if let Err(error) = outcome {
        log(&format!("stopped: {error}"));
        std::process::exit(1);
    }
}
