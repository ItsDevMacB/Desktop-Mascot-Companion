//! The battery and the processor.

use std::path::Path;

const SUPPLIES: &str = "/sys/class/power_supply";
/// With this much left or less, in hundredths, it is running out.
const LOW: u64 = 15;

/// Something that a supply says about itself, without the end of line.
fn told(supply: &Path, what: &str) -> Option<String> {
    let text = std::fs::read_to_string(supply.join(what)).ok()?;
    Some(text.trim().to_string())
}

/// A battery of the computer: how much it has left, in hundredths, and whether it is going down. Those of
/// mice, keyboards and headsets say that they belong to a device.
fn battery_at(supply: &Path) -> Option<(u64, bool)> {
    let is_ours = told(supply, "type")? == "Battery"
        && told(supply, "scope").is_none_or(|scope| scope != "Device")
        && told(supply, "present").is_none_or(|present| present != "0");
    if !is_ours {
        return None;
    }
    let left = told(supply, "capacity")?.parse().ok().filter(|it| *it <= 100)?;
    let goes_down = told(supply, "status").is_some_and(|status| status == "Discharging");
    Some((left, goes_down))
}

/// Whether it is plugged into the wall, as far as a supply knows.
fn is_wall(supply: &Path) -> bool {
    told(supply, "type").is_some_and(|kind| kind == "Mains")
        && told(supply, "online").is_some_and(|online| online != "0")
}

fn battery_in(folder: &Path) -> Option<(bool, bool)> {
    let supplies: Vec<_> = std::fs::read_dir(folder).ok()?.flatten().map(|it| it.path()).collect();
    let batteries: Vec<_> = supplies.iter().filter_map(|it| battery_at(it)).collect();
    let left = batteries.iter().map(|(left, _)| left).sum::<u64>();
    let left = left.checked_div(batteries.len() as u64)?;
    // With two batteries, one rests while the other one goes down.
    let drains =
        batteries.iter().any(|(_, goes_down)| *goes_down) && !supplies.iter().any(|it| is_wall(it));
    Some((drains && left <= LOW, drains))
}

/// Whether it is about to run out, and whether it is being used up. Nothing without a battery.
pub fn battery() -> Option<(bool, bool)> {
    battery_in(Path::new(SUPPLIES))
}

/// The time that the processors have rested and all the time there has been, from the text of /proc/stat.
fn times(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find_map(|line| line.strip_prefix("cpu "))?;
    // user nice system idle iowait irq softirq steal. What follows is already counted in the first two.
    let fields: Vec<u64> =
        line.split_ascii_whitespace().take(8).map_while(|it| it.parse().ok()).collect();
    let rested = fields.get(3)?.saturating_add(fields.get(4).copied().unwrap_or(0));
    Some((rested, fields.iter().fold(0, |all, it| all.saturating_add(*it))))
}

#[derive(Default)]
pub struct Processor {
    rested: u64,
    total: u64,
}

impl Processor {
    fn take(&mut self, (rested, total): (u64, u64)) -> f64 {
        // The time waiting for the disk may go back a little.
        let (resting, passed) =
            (rested.saturating_sub(self.rested), total.saturating_sub(self.total));
        let is_first = self.total == 0;
        (self.rested, self.total) = (rested, total);
        if is_first || passed == 0 {
            0.0
        } else {
            passed.saturating_sub(resting) as f64 / passed as f64
        }
    }

    /// How busy it has been since the last time that this was asked, from 0 to 1.
    pub fn load(&mut self) -> f64 {
        let text = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        times(&text).map_or(0.0, |now| self.take(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A /sys/class/power_supply of its own.
    struct Supplies(PathBuf);

    impl Supplies {
        fn new(name: &str) -> Self {
            let folder = format!("desk-buddy-power-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn add(&self, name: &str, says: &[(&str, &str)]) {
            let supply = self.0.join(name);
            std::fs::create_dir_all(&supply).unwrap();
            for (what, value) in says {
                std::fs::write(supply.join(what), format!("{value}\n")).unwrap();
            }
        }
    }

    impl Drop for Supplies {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn cell<'a>(capacity: &'a str, status: &'a str) -> [(&'a str, &'a str); 3] {
        [("type", "Battery"), ("capacity", capacity), ("status", status)]
    }

    #[test]
    fn a_laptop_runs_out_only_while_it_is_unplugged() {
        let supplies = Supplies::new("laptop");
        supplies.add("AC", &[("type", "Mains"), ("online", "0")]);
        supplies.add("BAT0", &cell("15", "Discharging"));
        assert_eq!(battery_in(&supplies.0), Some((true, true)));
        supplies.add("BAT0", &cell("16", "Discharging"));
        assert_eq!(battery_in(&supplies.0), Some((false, true)));
        supplies.add("AC", &[("type", "Mains"), ("online", "1")]);
        supplies.add("BAT0", &cell("5", "Discharging"));
        assert_eq!(battery_in(&supplies.0), Some((false, false)), "plugged in");
    }

    #[test]
    fn two_batteries_are_one_and_that_of_a_mouse_is_none() {
        let supplies = Supplies::new("two");
        supplies.add("hidpp_battery_0", &{
            let [a, b, c] = cell("3", "Discharging");
            [a, b, c, ("scope", "Device")]
        });
        assert_eq!(battery_in(&supplies.0), None, "a desktop with a wireless mouse");
        supplies.add("BAT0", &cell("2", "Not charging"));
        supplies.add("BAT1", &cell("80", "Discharging"));
        assert_eq!(battery_in(&supplies.0), Some((false, true)));
        supplies.add("BAT1", &cell("20", "Discharging"));
        assert_eq!(battery_in(&supplies.0), Some((true, true)));
    }

    #[test]
    fn what_does_not_make_sense_is_no_battery() {
        let supplies = Supplies::new("odd");
        supplies.add("BAT0", &cell("1000", "Discharging"));
        supplies.add("BAT1", &cell("full", "Discharging"));
        supplies.add("BAT2", &[("type", "Battery"), ("capacity", "5"), ("present", "0")]);
        supplies.add("BAT3", &[]);
        assert_eq!(battery_in(&supplies.0), None);
        assert_eq!(battery_in(Path::new("/no/such/place")), None);
    }

    #[test]
    fn tells_how_busy_it_has_been_since_the_time_before() {
        let mut processor = Processor::default();
        let at = |text| times(text).unwrap();
        assert_eq!(processor.take(at("cpu  100 0 100 700 100 0 0 0 50 0\ncpu0 1 2 3")), 0.0);
        assert_eq!(processor.take(at("cpu  250 0 150 750 150 0 0 0 90 0")), 2.0 / 3.0);
        assert_eq!(processor.take(at("cpu  250 0 150 750 150 0 0 0 90 0")), 0.0);
        assert_eq!(processor.take(at("cpu  350 0 150 750 140 0 0 0 90 0")), 1.0);
        assert_eq!(times("cpu 1 2\n"), None);
        assert_eq!(times("intr 5"), None);
        assert!((0.0..=1.0).contains(&Processor::default().load()));
    }
}
