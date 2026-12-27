//! For how long nobody has touched the computer. The compositor says when it has been for a while, and when
//! it is over, so there is nothing to ask it in between.

use super::State;
use std::time::{Duration, Instant};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};

/// Until then it is as if somebody were there.
const A_WHILE: Duration = Duration::from_secs(30);
/// Since this version it can be asked about the hands alone. The other way, a video that keeps the screen on
/// counts as somebody.
const KNOWS_HANDS: u32 = 2;

pub(super) struct Rest {
    notification: ExtIdleNotificationV1,
    /// When the while was up.
    since: Option<Instant>,
}

impl Rest {
    pub fn length(&self) -> Duration {
        self.since.map_or(Duration::ZERO, |it| it.elapsed() + A_WHILE)
    }
}

impl Drop for Rest {
    fn drop(&mut self) {
        self.notification.destroy();
    }
}

impl State {
    /// Asks to be told, as soon as there is somebody to ask about.
    pub(super) fn watch_rest(&mut self) {
        let (Some(maker), Some(seat), None) = (&self.kit.idleness, self.seats.first(), &self.rest)
        else {
            return;
        };
        let (millis, handle) = (A_WHILE.as_millis() as u32, &self.kit.handle);
        let notification = if maker.version() >= KNOWS_HANDS {
            maker.get_input_idle_notification(millis, &seat.seat, handle, ())
        } else {
            maker.get_idle_notification(millis, &seat.seat, handle, ())
        };
        self.rest = Some(Rest { notification, since: None });
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        notification: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(rest) = state.rest.as_mut().filter(|it| it.notification == *notification) else {
            return;
        };
        match event {
            ext_idle_notification_v1::Event::Idled => rest.since = Some(Instant::now()),
            ext_idle_notification_v1::Event::Resumed => rest.since = None,
            _ => {}
        }
    }
}
