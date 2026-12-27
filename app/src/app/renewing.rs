//! Becoming a newer version: tells you that there is one, brings it if you say yes, while the pet unpacks it,
//! and lets the system put it in the place of this one.

use super::*;
use crate::event::Notice;
use crate::page::Card;
use crate::release::Version;
use crate::updates::{Change, Stage};

/// For how many seconds the pet is seen getting into its box, at least.
const SHOW: u32 = 4;
/// It is not waited for longer than this: it may be busy, or nowhere to be seen.
const PATIENCE: Duration = Duration::from_secs(15);
/// Once the system has the new one, this one is told to leave. If nobody does by then, it went wrong.
const CHANGEOVER: Duration = Duration::from_secs(120);
/// It insists on the same version after this many seconds.
const AGAIN: i64 = 20 * 60 * 60;

/// What is going on with the new version, besides what updates.rs knows.
#[derive(Default)]
pub(super) struct Renewal {
    /// What the pet is told: see `update` in pet.luau.
    news: Value,
    /// It was ordered before knowing whether there was anything new.
    is_ordered: bool,
    /// Since when it is at it.
    since: Option<Instant>,
    /// For how many seconds it has been seen unpacking.
    seen: u32,
    /// Since when the system has it.
    given: Option<Instant>,
    /// What came out of the last time that you asked, as the key of its text.
    note: &'static str,
}

fn seconds_now() -> i64 {
    let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
    since.map_or(0, |it| it.as_secs() as i64)
}

/// Whether the one that ran the last time was an older one. The first ones did not leave their number, but
/// they did say that they had settled.
fn has_grown(before: &str, is_settled: bool, own: Version) -> bool {
    match Version::parse(before) {
        Some(before) => before < own,
        None => is_settled,
    }
}

impl App {
    /// The first thing: if this one is newer than the last one that ran, the pet comes out of the box.
    pub(super) fn mind_version(&mut self) {
        let own = Version::own();
        let is_new = has_grown(self.config.text("version"), self.config.is_on("is_settled"), own);
        self.config.set("version", json!(own.to_string()));
        if is_new {
            self.show_update("updated", "tag.updated", None);
        } else {
            self.config.set("news", json!(""));
        }
    }

    fn fill(&self, key: &str, version: &str) -> String {
        self.texts.get(key).replace("{version}", version)
    }

    /// Lets the pet know. What it holds up is a text of its own, by its key.
    fn show_update(&mut self, state: &str, tag: &str, progress: Option<f64>) {
        let done = progress.map_or(100, |it| (it * 100.0) as i64);
        let tag = self.fill(tag, &Version::own().to_string()).replace("{done}", &done.to_string());
        self.renewal.news = json!({ "state": state, "tag": tag, "progress": progress });
        self.tell("update", self.renewal.news.clone());
    }

    /// What a pet that is about to come out has to know. It comes out of the box only once.
    pub(super) fn news_for_pet(&mut self) -> Value {
        if self.renewal.news["state"] == "updated" {
            std::mem::take(&mut self.renewal.news)
        } else {
            self.renewal.news.clone()
        }
    }

    pub(super) fn say(&self, title: String, body: String, offers: &[(&'static str, &str)]) {
        let offers = offers.iter().map(|(order, key)| (*order, self.texts.get(key).to_string()));
        let notice = Notice { title, body, offers: offers.collect() };
        if let Err(error) = platform::notify(self.main, &notice) {
            crate::log(&format!("the system does not take its notice: {error}"));
        }
    }

    // ── Offering it ──────────────────────────────────────────────────────────

    /// Once a day for each version, with the pet holding a present and a notice of the system.
    fn mind_offer(&mut self) {
        let Stage::Offered(release) = self.updates.stage() else { return };
        let (version, now) = (release.version.to_string(), seconds_now());
        let is_told = self.config.text("told_version") == version;
        if is_told && now - self.config.number("told_at") < AGAIN {
            return;
        }
        let notes = release.notes(self.texts.language).join("\n");
        self.config.set("told_version", json!(version));
        self.config.set("told_at", json!(now));
        self.show_update("offer", "tag.offer", None);
        if self.panel.is_none() {
            let offers = [("update", "update.now"), ("later", "update.later")];
            self.say(self.fill("update.offer", &version), notes, &offers);
        }
    }

    pub(super) fn hear_updates(&mut self) {
        for change in self.updates.hear() {
            match change {
                Change::Offer => {
                    self.renewal.note = "";
                    if std::mem::take(&mut self.renewal.is_ordered) {
                        self.renew();
                    }
                }
                Change::Progress(done) => {
                    self.show_update("updating", "tag.updating", Some(done));
                }
                Change::Here => {}
                Change::Failed => self.fall_back(),
                Change::UpToDate => self.renewal.note = "update.none",
                Change::Unknown => self.renewal.note = "update.unknown",
            }
        }
        self.mind_offer();
        self.paint_panel(false);
    }

    /// You want to know right now whether there is a new one.
    pub(super) fn ask_updates(&mut self) {
        self.renewal.note = "update.looking";
        self.updates.ask();
    }

    // ── Bringing it ──────────────────────────────────────────────────────────

    /// You have said yes.
    pub(super) fn renew(&mut self) {
        match self.updates.stage() {
            // Somebody else keeps it up to date, or there is no file for this computer.
            Stage::Offered(release) if release.parcel.is_none() => platform::open(&release.page()),
            Stage::Offered(_) => {
                self.updates.accept();
                self.renewal = Renewal { since: Some(Instant::now()), ..Renewal::default() };
                self.show_update("updating", "tag.updating", Some(0.0));
            }
            Stage::Nothing => {
                self.renewal.is_ordered = true;
                self.ask_updates();
            }
            Stage::Bringing(..) | Stage::Here(..) => {}
        }
    }

    /// Every second: looks for a new one if it is time, and puts it in its place once it is here and the pet
    /// has been seen unpacking it.
    pub(super) fn mind_updates(&mut self) {
        self.updates.mind(self.config.is_on("check_updates"));
        self.mind_offer();
        if self.renewal.given.is_some_and(|at| at.elapsed() > CHANGEOVER) {
            crate::log("the new version never took the place of this one");
            return self.fall_back();
        }
        self.renewal.seen += u32::from(self.doing == "unwrap");
        let Stage::Here(release, file) = self.updates.stage() else { return };
        let is_waited = self.renewal.since.is_some_and(|at| at.elapsed() < PATIENCE);
        let is_seen = self.pet.as_ref().is_some_and(|pet| !pet.is_covered);
        let is_early = is_seen && is_waited && self.renewal.seen < SHOW;
        if is_early || self.renewal.given.is_some() {
            return;
        }
        let (notes, file) = (release.notes(self.texts.language).join("\n"), file.clone());
        self.config.set("news", json!(notes));
        self.renewal.given = Some(Instant::now());
        self.show_update("updating", "tag.updating", None);
        if let Err(error) = platform::install(&file) {
            crate::log(&format!("the new version cannot be put in its place: {error}"));
            self.fall_back();
        }
    }

    /// It did not work out: this one goes on, and it can be tried again.
    fn fall_back(&mut self) {
        if self.renewal.given.is_some() {
            platform::take_back();
        }
        self.updates.give_back();
        self.renewal = Renewal { note: "update.failed", ..Renewal::default() };
        self.config.set("news", json!(""));
        self.show_update("failed", "tag.failed", None);
        let own = Version::own().to_string();
        let offers = [("update", "update.again"), ("page", "update.page")];
        self.say(self.texts.get("update.failed").into(), self.fill("update.stays", &own), &offers);
    }

    // ── In the menu ──────────────────────────────────────────────────────────

    pub(super) fn open_page(&self) {
        let home = format!("{}/latest", crate::release::HOME);
        let page = match self.updates.stage() {
            Stage::Offered(release) => release.page(),
            _ => home,
        };
        platform::open(&page);
    }

    /// What there is to say at the top of the menu.
    pub(super) fn card(&self) -> Card {
        match self.updates.stage() {
            Stage::Offered(release) => Card::Offer {
                version: release.version.to_string(),
                notes: release.notes(self.texts.language),
            },
            Stage::Bringing(release, done) => {
                Card::Bringing { version: release.version.to_string(), done: *done }
            }
            Stage::Here(release, _) => {
                Card::Bringing { version: release.version.to_string(), done: 1.0 }
            }
            Stage::Nothing if self.config.text("news").is_empty() => Card::Nothing,
            Stage::Nothing => Card::Fresh {
                version: Version::own().to_string(),
                notes: self.config.text("news").lines().map(String::from).collect(),
            },
        }
    }

    /// What the button that looks for a new one says.
    pub(super) fn update_note(&self) -> &'static str {
        match self.renewal.note {
            _ if self.updates.is_looking() => "update.looking",
            "" | "update.looking" => "update.look",
            note => note,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_out_of_the_box_only_when_it_is_newer() {
        let own = Version::parse("1.3.0").unwrap();
        assert!(has_grown("1.2.9", true, own));
        assert!(has_grown("", true, own), "from one of the first ones");
        assert!(!has_grown("", false, own), "the very first time");
        assert!(!has_grown("1.3.0", true, own));
        assert!(!has_grown("1.10.0", true, own), "back to an older one");
    }
}
