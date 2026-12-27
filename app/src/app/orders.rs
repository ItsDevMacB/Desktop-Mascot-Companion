//! What you choose and what it is told.

use super::*;

impl App {
    pub(super) fn set(&mut self, key: &str, value: Value) {
        if !self.config.set(key, value.clone()) {
            return;
        }
        if let Some(panel) = &mut self.panel {
            panel.redraw();
        }
        match key {
            "shown" => {
                self.hint(&value);
                if value == json!(true) && self.pet.is_none() {
                    if let Err(error) = self.come() {
                        crate::log(&format!("it cannot come out: {error}"));
                    }
                } else {
                    self.tell("shown", value);
                }
            }
            "quiet" => self.tell("quiet", value),
            "monitor" => self.look_around(),
            _ => self.reconfigure(false, key == "size"),
        }
        if key == "coat" {
            self.paint_icon();
        }
        // If there is still something of the other to follow, it finds it again at once.
        let is_dropped = key.starts_with("follow_") && !self.config.is_on(key);
        if is_dropped && self.claude.state() != "idle" {
            self.claude.forget();
            self.hear_agent("idle", None);
        }
        self.mind_chat();
        self.mind_keys();
    }

    pub(super) fn trick(&self, name: &str) {
        if self.script.knows(name) {
            self.tell("ask", json!({ "name": name }));
        } else {
            crate::log(&format!("it does not know how to {name}"));
        }
    }

    pub(super) fn toggle(&mut self, key: &str) {
        let is_on = self.config.is_on(key);
        self.set(key, json!(!is_on));
    }

    /// The first times that you hide it, it says where to find it.
    fn hint(&mut self, is_shown: &Value) {
        const TIMES: i64 = 2;
        let told = self.config.number("hints");
        if is_shown == &json!(true) || told >= TIMES {
            return;
        }
        self.config.set("hints", json!(told + 1));
        // Not every desktop has a place for icons.
        let key = if self.tray.is_some() { "hint.tray" } else { "hint.no_tray" };
        let (title, body) = (self.texts.get("hint.title").into(), self.texts.get(key).into());
        self.say(title, body, &[("show", "hint.back")]);
    }

    /// What comes from the command line, from a notice or from the menu of the icon: "trick cook", "agent
    /// working", "hide"…
    pub(super) fn obey(&mut self, order: &str) {
        let (event, payload) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
        match event {
            // Opened by hand: you want to see it.
            "show" | "" => self.set("shown", json!(true)),
            "hide" => self.set("shown", json!(false)),
            "toggle" => self.toggle("shown"),
            "quiet" if payload == "on" || payload == "off" => {
                self.set("quiet", json!(payload == "on"))
            }
            "quiet" => self.toggle("quiet"),
            "trick" => self.trick(payload),
            "agent" => self.hear_agent(payload, None),
            "menu" => self.toggle_panel(false),
            "open" => {
                self.set("shown", json!(true));
                if self.panel.is_none() {
                    self.toggle_panel(false);
                }
            }
            "look" => self.ask_updates(),
            "update" => self.renew(),
            "page" => self.open_page(),
            "seen" => {
                self.config.set("news", json!(""));
            }
            "configure" => {
                for word in payload.split_whitespace() {
                    match change_in(&self.config, word) {
                        Some(Change::Startup(is_on)) => {
                            platform::start_up(is_on);
                        }
                        Some(Change::Setting(key, value)) => self.set(&key, value),
                        None => crate::log(&format!("it makes no sense: {word}")),
                    }
                }
            }
            "quit" => self.should_quit = true,
            // How the system starts it, and what a notice is told when you do not feel like it.
            "start" | "later" => {}
            _ => crate::log(&format!("unknown order: {event}")),
        }
    }
}

// ── The command line ─────────────────────────────────────────────────────────

/// What the links that notices are made of may ask for. Any page could have one, so all of it is harmless.
const LINKS: &[&str] = &["open", "show", "update", "page", "later"];

/// The order that there is in the command line, or in a link like "deskbuddy:open".
pub fn order_in(words: &[String]) -> String {
    let order = words.join(" ");
    match order.strip_prefix("deskbuddy:") {
        Some(link) => {
            let link = link.trim_matches('/');
            LINKS.iter().find(|it| **it == link).unwrap_or(&"open").to_string()
        }
        None => order,
    }
}

enum Change {
    Startup(bool),
    Setting(String, Value),
}

/// Something like "size=large" or "startup=on".
fn change_in(config: &Config, word: &str) -> Option<Change> {
    match word.strip_prefix("startup=") {
        Some(how) => {
            ["off", "on"].iter().position(|it| *it == how).map(|it| Change::Startup(it == 1))
        }
        None => config.change_in(word).map(|(key, value)| Change::Setting(key, value)),
    }
}

/// `desk-buddy configure size=large startup=on`: how an installer leaves everything as you want it before
/// the first time. It does not come out.
pub fn configure(words: &[String]) -> Fallible {
    let mut config = Config::load();
    if !config.is_on("is_settled") {
        // From now on it is not up to the program to decide what starts with the session.
        config.set("is_settled", json!(true));
        config.set("version", json!(env!("CARGO_PKG_VERSION")));
    }
    for word in words {
        match change_in(&config, word) {
            Some(Change::Startup(is_on)) => {
                platform::start_up(is_on);
            }
            Some(Change::Setting(key, value)) => {
                config.set(&key, value);
            }
            None => return Err(format!("it makes no sense: {word}").into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(words: &[&str]) -> String {
        order_in(&words.iter().map(|it| it.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn a_link_may_only_ask_for_what_does_no_harm() {
        assert_eq!(order(&["trick", "cook"]), "trick cook");
        assert_eq!(order(&["deskbuddy:update"]), "update");
        assert_eq!(order(&["deskbuddy://show/"]), "show");
        assert_eq!(order(&["deskbuddy:quit"]), "open");
        assert_eq!(order(&["deskbuddy:configure coat=#000000"]), "open");
        assert_eq!(order(&[]), "");
    }

    #[test]
    fn tells_settings_from_starting_with_the_session() {
        let config = Config::with(json!({}));
        assert!(matches!(change_in(&config, "startup=on"), Some(Change::Startup(true))));
        assert!(matches!(change_in(&config, "startup=off"), Some(Change::Startup(false))));
        assert!(change_in(&config, "startup=maybe").is_none());
        let Some(Change::Setting(key, value)) = change_in(&config, "size=large") else { panic!() };
        assert_eq!((key.as_str(), value), ("size", json!("large")));
    }
}
