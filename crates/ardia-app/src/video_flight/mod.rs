#[cfg(windows)]
mod windows;

use ardia_state::TabId;
use serde_json::Value;

use crate::coordinator::AppCoordinator;

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
impl Place {
    fn toward(self, other: Place, t: f64) -> Place {
        let between = |a: f64, b: f64| a + (b - a) * t;
        Place {
            x: between(self.x, other.x),
            y: between(self.y, other.y),
            width: between(self.width, other.width),
            height: between(self.height, other.height),
        }
    }

    fn scaled(self, by: f64) -> Place {
        Place {
            x: self.x + self.width * (1.0 - by) / 2.0,
            y: self.y + self.height * (1.0 - by) / 2.0,
            width: self.width * by,
            height: self.height * by,
        }
    }

    fn fitting(self, shape: Place) -> Place {
        let by = (self.width / shape.width).min(self.height / shape.height);
        let (width, height) = (shape.width * by, shape.height * by);
        Place {
            x: self.x + (self.width - width) / 2.0,
            y: self.y + (self.height - height) / 2.0,
            width,
            height,
        }
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn eased(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let soft = t * t * (3.0 - 2.0 * t);
    1.0 - (1.0 - soft).powf(1.8)
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sighting {
    before: Option<Place>,
    now: Option<Place>,
    scale: f64,
    page_width: f64,
    hidden: bool,
    paused: bool,
    settled: bool,
    full: bool,
    video: bool,
}

fn sighting(told: &Value) -> Option<Sighting> {
    let number = |value: &Value| value.as_f64().filter(|n| n.is_finite());
    let place = |name: &str| {
        let list = told.get(name)?.as_array()?;
        let place = Place {
            x: number(list.first()?)?,
            y: number(list.get(1)?)?,
            width: number(list.get(2)?)?,
            height: number(list.get(3)?)?,
        };
        (place.width >= 16.0 && place.height >= 16.0).then_some(place)
    };
    let flag = |name: &str| told.get(name).and_then(Value::as_bool);
    Some(Sighting {
        before: place("before"),
        now: place("now"),
        scale: number(told.get("scale")?).filter(|scale| (0.1..=16.0).contains(scale))?,
        page_width: number(told.get("width")?)?,
        hidden: flag("hidden")?,
        paused: flag("paused")?,
        settled: flag("settled")?,
        full: flag("full")?,
        video: flag("video")?,
    })
}

const WATCH_SCRIPT: &str = include_str!("watch.js");
const FIND_SCRIPT: &str = include_str!("find.js");

fn find_script(wanted: &str) -> String {
    format!("const wanted = \"{wanted}\";\n{FIND_SCRIPT}")
}

#[cfg(windows)]
pub(crate) fn reduced_motion() -> bool {
    windows::reduced_motion()
}

impl AppCoordinator {
    pub(crate) fn start_video_flights(&self) {
        #[cfg(windows)]
        if self.config.reads_config_at_launch {
            windows::start();
        }
    }

    pub(crate) fn watch_video_place(&self, tab: &TabId) {
        if !flies() {
            return;
        }
        let watching = self.evaluate_page(tab, WATCH_SCRIPT);
        self.spawn(async move {
            watching.await;
        });
    }

    pub(crate) fn fly_video_full_screen(&self, tab: &TabId, on: bool) {
        self.find_video(tab, if on { &["at once", "full"] } else { &["page"] });
    }

    pub(crate) fn fly_video_out(&self, tab: &TabId, out: bool) {
        self.find_video(tab, if out { &["at once"] } else { &["back"] });
    }

    fn find_video(&self, tab: &TabId, wanted: &[&str]) {
        if !flies() {
            return;
        }
        for wanted in wanted {
            let found = self.evaluate_page(tab, &find_script(wanted));
            self.spawn(async move {
                let seen = found.await.as_ref().and_then(sighting).unwrap_or_default();
                tell(seen);
            });
        }
    }
}

fn flies() -> bool {
    #[cfg(windows)]
    return windows::started();
    #[cfg(not(windows))]
    false
}

fn tell(seen: Sighting) {
    #[cfg(windows)]
    windows::tell(seen);
    #[cfg(not(windows))]
    let _ = seen;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Place = Place {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1200.0,
    };
    const VIDEO: Place = Place {
        x: 60.0,
        y: 120.0,
        width: 1280.0,
        height: 720.0,
    };

    #[test]
    fn a_wide_video_fills_the_screen_from_side_to_side_and_keeps_its_shape() {
        let full = SCREEN.fitting(VIDEO);
        assert_eq!(full.width, 1920.0);
        assert_eq!(full.height, 1080.0);
        assert_eq!(full.y, 60.0);
    }

    #[test]
    fn the_movement_starts_soft_lands_gently_and_never_turns_back() {
        assert_eq!(eased(-1.0), 0.0);
        assert_eq!(eased(0.0), 0.0);
        assert_eq!(eased(1.0), 1.0);
        let steps: Vec<f64> = (0..=30).map(|i| eased(f64::from(i) / 30.0)).collect();
        assert!(steps.is_sorted());
        assert!(steps[1] < 0.02);
        assert!(1.0 - steps[29] < 0.01);
        assert_eq!(VIDEO.toward(SCREEN, 0.0), VIDEO);
        assert_eq!(VIDEO.toward(SCREEN, 1.0), SCREEN);
    }

    #[test]
    fn shrinking_keeps_the_middle_in_place() {
        let small = VIDEO.scaled(0.8);
        assert!((small.x + small.width / 2.0 - 700.0).abs() < 1e-9);
        assert!((small.y + small.height / 2.0 - 480.0).abs() < 1e-9);
    }

    #[test]
    fn a_page_answer_with_a_missing_or_tiny_video_has_no_place() {
        let told = serde_json::json!({
            "before": [60, 120, 1280, 720], "now": [0, 0, 1, 1], "scale": 1.25,
            "width": 1536, "hidden": false, "paused": false, "settled": true,
            "full": false, "video": true,
        });
        let seen = sighting(&told).unwrap();
        assert_eq!(seen.before, Some(VIDEO));
        assert_eq!(seen.now, None);
        assert_eq!(sighting(&serde_json::json!({ "scale": 0 })), None);
        assert_eq!(sighting(&Value::Null), None);
    }

    #[test]
    fn the_page_scripts_answer_as_the_bridge_expects() {
        for script in [WATCH_SCRIPT.to_owned(), find_script("page")] {
            assert!(crate::page_script::posts_its_result(&script));
            assert!(crate::page_script::posts_only_strings(&script));
        }
    }
}
