#[cfg(windows)]
mod windows;

use ardia_theme::color::RgbaColor;
use ardia_theme::wallpaper::{HOME, WallpaperColors};

use crate::coordinator::AppCoordinator;

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
const BLEND: f64 = 0.9;

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn parsed(text: &str) -> Option<WallpaperColors> {
    let told: serde_json::Value = serde_json::from_str(text).ok()?;
    let color = |name: &str| RgbaColor::parse_hex_rgb(told.get(name)?.as_str()?);
    Some(WallpaperColors {
        background: color("bg")?,
        accent: color("accent")?,
        text: color("text")?,
    })
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
struct Blend {
    from: WallpaperColors,
    to: Option<WallpaperColors>,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
impl Blend {
    fn at(&self, seconds: f64) -> (Option<WallpaperColors>, bool) {
        let t = seconds / BLEND;
        if t >= 1.0 {
            return (self.to, true);
        }
        let soft = t * t * (3.0 - 2.0 * t);
        let shown = self.from.toward(self.to.unwrap_or(HOME), soft as f32);
        (Some(shown), false)
    }
}

impl AppCoordinator {
    pub(crate) fn follow_wallpaper_colors(&self, on: bool) {
        #[cfg(windows)]
        if self.config.reads_config_at_launch {
            windows::follow(self, on);
        }
        #[cfg(not(windows))]
        let _ = on;
    }

    #[cfg(windows)]
    fn show_wallpaper_colors(&self) {
        self.theme_stale();
        self.signal.emit(ardia_ui::host_data::HostTopics::PLUGINS);
        self.wake();
    }
}

pub(crate) fn stop() {
    #[cfg(windows)]
    windows::stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAVED: &str = r##"{"bg":"#10111C","accent":"#5266EB","text":"#F5F5FA"}"##;

    #[test]
    fn a_half_written_or_foreign_file_gives_no_colors() {
        let read = parsed(SAVED).unwrap();
        assert_eq!(read.background, RgbaColor::hex(0x10111C));
        assert_eq!(read.accent, RgbaColor::hex(0x5266EB));
        assert_eq!(read.text, RgbaColor::hex(0xF5F5FA));
        assert_eq!(parsed(&SAVED[..30]), None);
        assert_eq!(parsed(""), None);
        assert_eq!(
            parsed(r##"{"bg":"navy","accent":"#5266EB","text":"#F5F5FA"}"##),
            None
        );
    }

    #[test]
    fn a_blend_moves_to_the_new_colors_or_back_to_navy_and_gold() {
        let from = parsed(SAVED).unwrap();
        let home = Blend { from, to: None };
        assert_eq!(home.at(0.0), (Some(from), false));
        let (nearly, done) = home.at(BLEND * 0.999);
        assert!(!done);
        assert!(nearly.unwrap().background.distance(HOME.background) < 0.01);
        assert_eq!(home.at(BLEND), (None, true));
    }
}
