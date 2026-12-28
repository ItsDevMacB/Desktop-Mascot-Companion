//! What it notices around it, and what it makes of it.

use super::*;

const HOT: f64 = 0.85;
/// An agent that says nothing for this long is taken for gone.
const SILENCE: Duration = Duration::from_secs(15 * 60);

impl App {
    /// Whether it is on the screen and may do as it likes: otherwise it has no use for what goes on.
    pub(super) fn is_awake(&self) -> bool {
        self.pet.as_ref().is_some_and(|pet| !pet.is_covered)
            && self.config.is_on("shown")
            && !self.config.is_on("quiet")
    }

    /// It hears the keyboard only while it may and has a use for it.
    pub(super) fn mind_keys(&mut self) {
        let wants = self.is_awake() && self.config.is_on("watch_typing");
        if wants != self.is_listening {
            self.is_listening = wants;
            platform::listen_to_keys(self.main, wants);
        }
    }

    pub(super) fn hear_agent(&mut self, state: &str, seconds: Option<u64>) {
        const ECHO: Duration = Duration::from_secs(5);
        if !["working", "waiting", "done", "failed", "idle"].contains(&state) {
            return crate::log(&format!("agents are never {state}"));
        }
        if self.agent.0 != state || self.agent.1.elapsed() >= ECHO {
            crate::trace(|| format!("agent {state} {seconds:?}"));
            self.agent = (state.into(), Instant::now());
            let news = json!({ "state": state, "seconds": seconds });
            self.tell("agent", news);
        }
    }

    /// In Claude Code or in its chat.
    fn follows_claude(&self) -> bool {
        self.config.is_on("follow_claude") || self.config.is_on("follow_chat")
    }

    fn look_at_claude(&mut self) {
        if self.follows_claude() {
            if let Some(news) = self.claude.look(self.config.is_on("follow_claude")) {
                self.hear_agent(news.state, news.seconds);
            }
        }
    }

    /// It looks at the chat only while it may and is there to be seen.
    pub(super) fn mind_chat(&mut self) {
        let wants = self.is_awake() && self.config.is_on("follow_chat");
        let (news, wake) = (self.chat_news.clone(), platform::waker(self.main, Wake::Chat));
        self.chat.listen(wants, move |is_answering| {
            if let Ok(mut it) = news.lock() {
                *it = is_answering;
            }
            wake();
        });
        if !wants {
            self.claude.hear_chat(None);
        }
    }

    pub(super) fn hear_chat(&mut self) {
        let news = self.chat_news.lock().map(|it| *it).unwrap_or_default();
        crate::trace(|| format!("chat {news:?}"));
        self.claude.hear_chat(news.filter(|_| self.config.is_on("follow_chat")));
        self.look_at_claude();
    }

    pub(super) fn feel(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        let limit =
            Duration::from_secs(self.config.number("sleep_after").clamp(1, 600) as u64 * 60);
        let is_away = platform::idle() >= limit;
        if is_away != self.is_away {
            self.is_away = is_away;
            self.tell("away", json!(is_away));
        }
        if self.ticks.is_multiple_of(2) {
            self.look_at_claude();
        }
        let is_followed = self.follows_claude() && self.agent.0 == self.claude.state();
        if self.agent.0 != "idle" && !is_followed && self.agent.1.elapsed() > SILENCE {
            self.hear_agent("idle", None);
        }
        if self.ticks.is_multiple_of(5) {
            // Windows does not always tell that the taskbar has moved.
            self.look_around();
            self.hot_looks = if self.processor.load() >= HOT { self.hot_looks + 1 } else { 0 };
            self.tell("hot", json!(self.hot_looks >= 3));
            self.feel_battery();
            match &mut self.tray {
                Some(tray) => tray.insist(),
                None => self.paint_icon(),
            }
        }
        self.mind_fullscreen();
        self.mind_keys();
        self.mind_ears();
        self.mind_chat();
        self.mind_updates();
        self.offer_tray();
    }

    pub(super) fn feel_battery(&mut self) {
        let Some((is_weak, drains)) = platform::battery() else { return };
        self.tell("weak", json!(is_weak));
        if self.was_draining == Some(true) && !drains && !self.config.is_on("quiet") {
            // Somebody has just plugged the computer in.
            self.trick("charge");
        }
        self.was_draining = Some(drains);
    }

    /// Whether something in fullscreen takes up its monitor, and it has to make way for it.
    pub(super) fn is_covered(&mut self) -> bool {
        !self.config.is_on("above_fullscreen") && self.cover.is_over(&self.output)
    }

    pub(super) fn mind_fullscreen(&mut self) {
        let (is_covered, is_above_all) = (self.is_covered(), self.config.is_on("above_fullscreen"));
        // Not over its own menus.
        let may_rise = self.panel.is_none() && self.tray_menus == 0;
        let Some(pet) = &mut self.pet else { return };
        pet.cover(is_covered);
        pet.rise(is_above_all);
        if !is_covered && may_rise && self.ticks.is_multiple_of(5) {
            pet.raise();
        }
    }

    /// Something has started or stopped playing.
    pub(super) fn mind_media(&mut self) {
        self.playing = self.media.lock().map(|it| it.clone()).unwrap_or_default();
        self.media_kind = self.playing.as_ref().and_then(|it| match self.script.kind_of(it) {
            Ok(kind) => Some(kind),
            Err(error) => {
                crate::log(&format!("music or video: {error}"));
                None
            }
        });
        crate::trace(|| format!("media {:?} {:?}", self.media_kind, self.playing));
        self.tell("media", json!(self.media_kind));
        self.mind_ears();
    }

    /// It listens to the music only while there is some and it is there to dance.
    pub(super) fn mind_ears(&mut self) {
        let wants = self.is_awake() && self.media_kind.as_deref() == Some("music");
        self.ears.listen(wants, platform::waker(self.main, Wake::Beat));
    }
}
