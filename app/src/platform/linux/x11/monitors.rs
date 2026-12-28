//! The monitors, what the panels leave free of them, and whether something in fullscreen covers one.

use super::link::Link;
use super::shapes::{is_empty, meet};
use crate::geometry::{Output, Rect};
use crate::Fallible;
use x11rb::connection::RequestConnection;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::resource_manager;

/// The resolution that is 100 %, in dots per inch, and the largest one to be believed.
const DOTS: f64 = 96.0;
const MOST_DOTS: f64 = DOTS * 10.0;

/// Desktops with a scale tell it to X11 programs as the resolution of the letters.
fn scale_of(dots: Option<f64>) -> f64 {
    dots.filter(|it| (DOTS..=MOST_DOTS).contains(it)).map_or(1.0, |it| it / DOTS)
}

fn scale(link: &Link) -> Fallible<f64> {
    let about = resource_manager::new_from_default(&link.conn)?;
    Ok(scale_of(about.get_value::<f64>("Xft.dpi", "").ok().flatten()))
}

/// What the panels leave free of the desktop in use, all the monitors together.
fn work_area(link: &Link) -> Fallible<Option<Rect>> {
    let ask = |name| link.numbers(link.root, name, AtomEnum::CARDINAL);
    let desktop = ask(link.atoms._NET_CURRENT_DESKTOP)?.first().copied().unwrap_or(0);
    Ok(area_of(&ask(link.atoms._NET_WORKAREA)?, desktop as usize))
}

/// There are four numbers for each desktop, or for the first one only.
fn area_of(all: &[u32], desktop: usize) -> Option<Rect> {
    let areas = all.as_chunks::<4>().0;
    let near = |it: u32| i32::try_from(it).ok().filter(|it| *it <= u16::MAX.into());
    let [left, top, width, height] = *areas.get(desktop).or(areas.first())?;
    let (left, top) = (near(left)?, near(top)?);
    Some(Rect { left, top, right: left + near(width)?, bottom: top + near(height)? })
}

/// The part of a monitor that is free. If that is less than half of it, it is not about this monitor.
fn work_in(bounds: Rect, area: Option<Rect>) -> Rect {
    let free = area.map(|it| meet(bounds, it));
    free.filter(|it| it.width() * 2 >= bounds.width() && it.height() * 2 >= bounds.height())
        .unwrap_or(bounds)
}

fn output(name: String, bounds: Rect, scale: f64, area: Option<Rect>) -> Output {
    let work = work_in(bounds, area);
    Output {
        name,
        width: bounds.width() as f64 / scale,
        height: bounds.height() as f64 / scale,
        scale,
        taskbar: (bounds.bottom - work.bottom) as f64 / scale,
        bounds,
        work,
    }
}

/// The names and the places of those that are on, or of the whole desktop where nobody tells them apart.
fn places(link: &Link) -> Fallible<Vec<(String, Rect)>> {
    let conn = &link.conn;
    let all = conn.get_geometry(link.root)?.reply()?;
    let all = rect(0, 0, all.width, all.height);
    let has_names = conn.extension_information(randr::X11_EXTENSION_NAME)?.is_some()
        && conn
            .randr_query_version(1, 5)?
            .reply()
            .is_ok_and(|it| (it.major_version, it.minor_version) >= (1, 5));
    let mut found = Vec::new();
    if has_names {
        for it in conn.randr_get_monitors(link.root, true)?.reply()?.monitors {
            let name = conn.get_atom_name(it.name)?.reply()?.name;
            // The one of a virtual screen may say that it is larger than there is.
            let bounds = meet(all, rect(it.x, it.y, it.width, it.height));
            found.push((String::from_utf8_lossy(&name).into_owned(), bounds));
        }
        found.retain(|(_, bounds)| !is_empty(bounds));
    }
    if found.is_empty() {
        found.push(("screen".into(), all));
    }
    Ok(found)
}

fn rect(x: i16, y: i16, width: u16, height: u16) -> Rect {
    let (left, top) = (x.into(), y.into());
    Rect { left, top, right: left + i32::from(width), bottom: top + i32::from(height) }
}

pub(super) fn count(link: &Link) -> Fallible<Vec<Output>> {
    let (scale, area) = (scale(link)?, work_area(link)?);
    let places = places(link)?.into_iter();
    Ok(places.map(|(name, bounds)| output(name, bounds, scale, area)).collect())
}

/// The one with the pointer.
pub(super) fn at_hand(link: &Link, among: &[Output]) -> Fallible<Option<Output>> {
    let it = link.conn.query_pointer(link.root)?.reply()?;
    let (x, y) = (it.root_x.into(), it.root_y.into());
    let has = |it: &Rect| (it.left..it.right).contains(&x) && (it.top..it.bottom).contains(&y);
    Ok(among.iter().find(|output| has(&output.bounds)).cloned())
}

/// Whether the window in use is in fullscreen and fills that monitor.
pub(super) fn is_covered(link: &Link, bounds: &Rect) -> Fallible<bool> {
    let atoms = &link.atoms;
    let active = link.numbers(link.root, atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)?;
    let Some(window) = active.first().copied().filter(|it| *it != x11rb::NONE) else {
        return Ok(false);
    };
    let state = link.numbers(window, atoms._NET_WM_STATE, AtomEnum::ATOM)?;
    if !state.contains(&atoms._NET_WM_STATE_FULLSCREEN) {
        return Ok(false);
    }
    let ((left, top), size) = (link.corner(window)?, link.conn.get_geometry(window)?.reply()?);
    let (right, bottom) = (left + i32::from(size.width), top + i32::from(size.height));
    Ok(meet(*bounds, Rect { left, top, right, bottom }) == *bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: Rect = Rect { left: 1920, top: 0, right: 3840, bottom: 1080 };

    #[test]
    fn letters_say_the_scale_but_never_less_than_one() {
        let scales = [None, Some(96.0), Some(144.0), Some(72.0), Some(9999.0), Some(f64::NAN)];
        assert_eq!(scales.map(scale_of), [1.0, 1.0, 1.5, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn every_desktop_has_its_own_free_area() {
        let all = [0, 0, 1920, 1080, 0, 30, 1920, 1000];
        let second = Rect { left: 0, top: 30, right: 1920, bottom: 1030 };
        assert_eq!(area_of(&all, 1), Some(second));
        assert_eq!(area_of(&all, 7).map(|it| it.bottom), Some(1080), "there is only one for all");
        assert_eq!(area_of(&[], 0), None);
        assert_eq!(area_of(&[0, 0, u32::MAX, 5], 0), None);
    }

    #[test]
    fn a_panel_at_the_bottom_is_the_taskbar_at_100_percent() {
        let area = Rect { left: 0, top: 0, right: 3840, bottom: 1020 };
        let it = output("DP-1".into(), MONITOR, 1.5, Some(area));
        assert_eq!((it.width, it.height, it.taskbar), (1280.0, 720.0, 40.0));
        assert_eq!((it.work.left, it.work.bottom), (1920, 1020));
    }

    #[test]
    fn a_free_area_that_makes_no_sense_is_ignored() {
        let elsewhere = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
        let tiny = Rect { left: 1920, top: 0, right: 1930, bottom: 10 };
        for area in [Some(elsewhere), Some(tiny), None] {
            assert_eq!(work_in(MONITOR, area), MONITOR);
        }
    }
}
