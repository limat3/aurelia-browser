use std::sync::{Arc, RwLock};

use crate::color::RgbaColor;
use crate::profile_theme::{
    Backdrop, BackdropTint, CustomBackdrop, Theme, ThemeFamily, ThemeMode, ThemeTexture,
};
use crate::tokens::{self, ColorRoles, ProfileColor};

const READABLE: f32 = 4.6;
const STEP: f32 = 0.04;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallpaperColors {
    pub background: RgbaColor,
    pub accent: RgbaColor,
    pub text: RgbaColor,
}

pub const HOME: WallpaperColors = WallpaperColors {
    background: RgbaColor::hex(0x141A2C),
    accent: RgbaColor::hex(0xD9B24A),
    text: RgbaColor::hex(0xECECEF),
};

impl WallpaperColors {
    pub fn toward(self, other: Self, t: f32) -> Self {
        WallpaperColors {
            background: self.background.mix(other.background, t),
            accent: self.accent.mix(other.accent, t),
            text: self.text.mix(other.text, t),
        }
    }

    pub fn dark(self) -> bool {
        !self.background.is_light()
    }

    pub fn roles(self) -> ColorRoles {
        let bg = self.background;
        let strongest = if self.dark() {
            RgbaColor::WHITE
        } else {
            RgbaColor::BLACK
        };
        let grounds = [bg, bg.mix(strongest, 0.13)];
        let text = readable(self.text, strongest, &grounds);
        let live = bg.mix(text, 0.13);
        let card = bg.mix(text, 0.06);
        let line = bg.mix(text, 0.16);
        let accent = readable(self.accent, text, &grounds);
        let quiet = readable(text.mix(bg, 0.35), text, &grounds);
        let on_accent = [RgbaColor::hex(0x111318), RgbaColor::WHITE]
            .into_iter()
            .max_by(|a, b| {
                a.contrast_ratio(accent)
                    .total_cmp(&b.contrast_ratio(accent))
            })
            .unwrap_or(RgbaColor::WHITE);
        let over = |alpha: f32| text.with_alpha(alpha);
        ColorRoles {
            grain: 0.0,
            card,
            card_edge: line,
            divider: line,
            text_primary: text,
            text_tab: text.mix(quiet, 0.5),
            text_secondary: quiet,
            text_tertiary: quiet,
            icon: text.mix(quiet, 0.5),
            icon_disabled: over(0.35),
            mark: text,
            tab_hover: over(0.08),
            tab_pressed: over(0.16),
            tab_selected: over(0.13),
            tab_selected_text: text,
            toolbar_hover: over(0.08),
            toolbar_pressed: over(0.16),
            url_pill: over(0.06),
            panel: card,
            panel_border: line,
            row_selected: over(0.13),
            row_hover: over(0.07),
            command_bar_selected: accent.with_alpha(0.18),
            command_bar_hover: over(0.07),
            selection: accent.with_alpha(0.35),
            placeholder: quiet,
            chip_text: quiet,
            chip_border: line,
            go_button: accent,
            go_button_hover: accent.mix(text, 0.12),
            go_button_pressed: accent.mix(bg, 0.12),
            ntp_bar_solid: card,
            ntp_bar_border: line,
            accent,
            popover_fill: card,
            popover_tint: card,
            popover_border: line,
            tooltip_fill: card,
            tooltip_ring: line,
            tooltip_text: text,
            on_primary: on_accent,
            ring_radio_on: accent,
            control: over(0.08),
            control_hover: over(0.12),
            control_pressed: over(0.16),
            control_border: line,
            field: over(0.05),
            field_border: line,
            form_accent: accent,
            form_accent_pressed: accent.mix(bg, 0.12),
            on_accent,
            search_flash: accent.with_alpha(0.22),
            toast_fill: live,
            ..*tokens::roles(self.dark())
        }
    }

    pub fn theme(self, color: ProfileColor) -> Theme {
        let roles = crate::theme_file::base_roles(self.dark());
        Theme {
            row_selected_text: roles.tab_selected_text,
            pinned_divider: roles.divider,
            adaptive_ink: false,
            high_contrast_text: false,
            family: ThemeFamily::Preset(color),
            nearest: ThemeFamily::Preset(color),
            backdrop: Backdrop {
                tint: BackdropTint::new(self.background, false),
                custom: Some(CustomBackdrop {
                    colors: vec![self.background],
                    opacity: 1.0,
                    base_alpha: 1.0,
                    grain: 0.0,
                    texture: ThemeTexture::Grain,
                    appearance: ThemeMode::Auto,
                    angle: 0.0,
                }),
                appearance: ThemeMode::Auto,
            },
            window_tint: [self.background; 2],
            power_up_color: Some(roles.accent),
            power_up_palette: vec![roles.accent],
            custom: None,
            roles,
        }
    }
}

fn readable(ink: RgbaColor, toward: RgbaColor, grounds: &[RgbaColor]) -> RgbaColor {
    let mut t = 0.0;
    loop {
        let tried = ink.mix(toward, t);
        if t >= 1.0
            || grounds
                .iter()
                .all(|ground| tried.contrast_ratio(*ground) >= READABLE)
        {
            return tried;
        }
        t = (t + STEP).min(1.0);
    }
}

type Shown = Arc<(WallpaperColors, ColorRoles)>;

static SHOWN: RwLock<Option<Shown>> = RwLock::new(None);

fn current() -> Option<Shown> {
    SHOWN
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

pub fn set(colors: Option<WallpaperColors>) -> bool {
    if shown() == colors {
        return false;
    }
    *SHOWN
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
        colors.map(|colors| Arc::new((colors, colors.roles())));
    crate::theme_file::bump_revision();
    true
}

pub fn shown() -> Option<WallpaperColors> {
    current().map(|shown| shown.0)
}

pub(crate) fn roles_for(dark: bool) -> Option<ColorRoles> {
    current()
        .filter(|shown| shown.0.dark() == dark)
        .map(|shown| shown.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors(background: u32, accent: u32, text: u32) -> WallpaperColors {
        WallpaperColors {
            background: RgbaColor::hex(background),
            accent: RgbaColor::hex(accent),
            text: RgbaColor::hex(text),
        }
    }

    #[test]
    fn text_and_highlight_stay_readable_on_any_wallpaper_and_halfway_between_two() {
        let looks = [
            HOME,
            colors(0x10111C, 0x5266EB, 0xF5F5FA),
            colors(0x0F161C, 0x78B2EB, 0xFCFDFE),
            colors(0xF4EFE6, 0xB08A3C, 0x2B2418),
            colors(0x808080, 0x808080, 0x808080),
        ];
        for from in looks {
            for to in looks {
                for step in 0..=8 {
                    let look = from.toward(to, step as f32 / 8.0);
                    let roles = look.roles();
                    let strongest = if look.dark() {
                        RgbaColor::WHITE
                    } else {
                        RgbaColor::BLACK
                    };
                    for ground in [look.background, roles.card] {
                        let best = strongest.contrast_ratio(ground).min(4.5);
                        for ink in [
                            roles.text_primary,
                            roles.text_secondary,
                            roles.placeholder,
                            roles.accent,
                        ] {
                            assert!(
                                ink.contrast_ratio(ground) >= best - 0.05,
                                "{ink:?} on {ground:?}"
                            );
                        }
                    }
                    assert!(roles.on_accent.contrast_ratio(roles.accent) >= 4.0);
                    assert_eq!(roles.dark, look.dark());
                }
            }
        }
    }

    #[test]
    fn a_blend_starts_and_ends_on_the_given_colors() {
        let to = colors(0x10111C, 0x5266EB, 0xF5F5FA);
        assert_eq!(HOME.toward(to, 0.0), HOME);
        assert_eq!(HOME.toward(to, 1.0), to);
    }

    #[test]
    fn the_window_takes_the_wallpaper_background() {
        let look = colors(0x10111C, 0x5266EB, 0xF5F5FA);
        let theme = look.theme(ProfileColor::Green);
        assert_eq!(theme.window_tint, [look.background; 2]);
        assert_eq!(
            theme
                .treatment()
                .composite(0.5, 0.5, RgbaColor::WHITE)
                .quantized(),
            look.background.quantized()
        );
    }
}
