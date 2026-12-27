//! Its menu, and the icon by the clock with the other one.

use super::*;
use crate::event::TrayItem;
use crate::page::Card;

const DRAWING_MS: u64 = 83;

impl App {
    pub(super) fn toggle_panel(&mut self, is_beside: bool) {
        const JUST_NOW: Duration = Duration::from_millis(300);
        // Clicking the icon with the menu open first takes the focus away from it, which closes it.
        if self.panel.is_some() || self.panel_closed.is_some_and(|at| at.elapsed() < JUST_NOW) {
            return self.close_panel();
        }
        let anchor = self.pet.as_ref().filter(|_| is_beside).map(|pet| pet.body());
        match Panel::open(&self.output, anchor) {
            Ok(panel) => {
                self.panel = Some(panel);
                self.tell("editing", json!(true));
                self.updates.freshen(self.config.is_on("check_updates"));
                self.paint_panel(false);
                if let Some(panel) = &self.panel {
                    panel.show();
                }
            }
            Err(error) => crate::log(&format!("the menu does not open: {error}")),
        }
    }

    /// Not while something of its own is open over it, which would go with it.
    pub(super) fn close_panel(&mut self) {
        if self.panel.take_if(|panel| !panel.is_busy).is_some() {
            self.panel_closed = Some(Instant::now());
            self.tell("editing", json!(false));
        }
    }

    pub(super) fn paint_panel(&mut self, is_new_frame: bool) {
        let (card, update_note) = match self.panel {
            Some(_) => (self.card(), self.update_note()),
            None => return,
        };
        let Some(panel) = &mut self.panel else { return };
        let monitors: Vec<String> = outputs().into_iter().map(|it| it.name).collect();
        let sight = Sight {
            config: &self.config,
            texts: &self.texts,
            script: &self.script,
            monitors: &monitors,
            doing: &self.doing,
            title: self.playing.as_ref().map_or("", |it| &it.title),
            starts_up: platform::starts_up(),
            card,
            update_note,
        };
        let painted = panel.paint(&sight, is_new_frame);
        self.next_drawing = Instant::now() + Duration::from_millis(DRAWING_MS);
        if let Err(error) = painted {
            // Opening it again, it starts from scratch.
            crate::log(&format!("the menu cannot be painted: {error}"));
            self.close_panel();
        }
    }

    pub(super) fn act(&mut self, action: Action) {
        match action {
            Action::Tab(tab) => {
                if let Some(panel) = &mut self.panel {
                    panel.go_to(tab);
                }
            }
            Action::Trick(name) => self.trick(&name),
            Action::Surprise => {
                self.trick(any_trick(self.epoch.elapsed().subsec_nanos() as usize / 1000))
            }
            Action::Set(key, value) => self.set(&key, value),
            Action::Startup(is_on) => {
                platform::start_up(is_on);
            }
            Action::Order(order) => self.obey(order),
            Action::PickColor => {
                if let Some(panel) = &mut self.panel {
                    let current = self.config.text("coat");
                    panel.ask_color(self.main, current);
                }
            }
        }
        self.paint_panel(false);
    }

    /// The colour dialog is over, with a colour or without one.
    pub(super) fn take_color(&mut self, color: Option<String>) {
        if let Some(panel) = &mut self.panel {
            panel.is_busy = false;
            panel.show();
        }
        if let Some(color) = color {
            self.set("coat", json!(color));
        }
        self.paint_panel(false);
    }

    /// What the menu of its icon has in it. Each one is an order.
    fn tray_items(&self) -> Vec<TrayItem> {
        let item = |order, key: &str, is_on| {
            let text = self.texts.get(key).to_string();
            TrayItem { order, text, is_on }
        };
        let news = match self.card() {
            Card::Offer { version, .. } => Some(TrayItem {
                order: "update",
                text: self.texts.get("update.to").replace("{version}", &version),
                is_on: false,
            }),
            _ => None,
        };
        let usual = [
            item("menu", "win.open", false),
            item("toggle", "panel.show", self.config.is_on("shown")),
            item("quiet", "panel.quiet", self.config.is_on("quiet")),
            item("quit", "win.quit", false),
        ];
        news.into_iter().chain(usual).collect()
    }

    /// Some systems want to know what is in it before anybody asks for it.
    pub(super) fn offer_tray(&mut self) {
        let items = self.tray_items();
        if let Some(tray) = &mut self.tray {
            tray.offer(items);
        }
    }

    pub(super) fn open_tray_menu(&mut self, at: (i32, i32)) {
        self.offer_tray();
        if self.tray.as_ref().is_some_and(|tray| tray.ask(at)) {
            self.tray_menus += 1;
        }
    }

    /// Nothing if it was closed without choosing.
    pub(super) fn choose_in_tray(&mut self, order: Option<&'static str>) {
        self.tray_menus = self.tray_menus.saturating_sub(1);
        if let Some(order) = order {
            self.obey(order);
        }
    }

    pub(super) fn paint_icon(&mut self) {
        let side = Tray::side();
        // Its body is 36 units wide.
        let unit = side as f64 / 36.0;
        let height = (side + (24.0 * unit) as i32) / 2;
        let Some(drawing) = self.script.act(STANDING, Some(1), unit, side, height) else { return };
        let done = match &mut self.tray {
            Some(tray) => tray.change(&drawing),
            None => Tray::new(self.main, &drawing, self.texts.get("win.tip"))
                .map(|tray| self.tray = Some(tray)),
        };
        if let Err(error) = done {
            crate::log(&format!("it has no icon: {error}"));
        }
    }

    pub(super) fn handle_panel(&mut self, event: PanelEvent) {
        let Some(panel) = &mut self.panel else { return };
        let action = match event {
            PanelEvent::Left => return self.close_panel(),
            PanelEvent::Key(Key::Escape) => return self.close_panel(),
            PanelEvent::Move(at) => return panel.point(at),
            PanelEvent::Click => panel.click(),
            PanelEvent::Key(key) => panel.key(key),
            PanelEvent::Wheel(notches) => {
                panel.wheel(notches);
                None
            }
            PanelEvent::Paint => None,
        };
        match action {
            Some(action) => self.act(action),
            None => self.paint_panel(false),
        }
    }
}
