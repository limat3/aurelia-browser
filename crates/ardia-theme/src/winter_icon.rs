use crate::color::{Hsl, RgbaColor};
use crate::profile_theme::ProfileLook;

pub const SQUIRCLE_PATH: &str = "M 395.4 0 L 628.6 0 C 695.1 0 769.5 0 821.3 10.6 C 916.4 28.3 995.7 107.6 1013.4 202.7 C 1024 254.5 1024 328.9 1024 395.4 L 1024 628.6 C 1024 695.1 1024 769.5 1013.4 821.3 C 995.7 916.4 916.4 995.7 821.3 1013.4 C 769.5 1024 695.1 1024 628.6 1024 L 395.4 1024 C 328.9 1024 254.5 1024 202.7 1013.4 C 107.6 995.7 28.3 916.4 10.6 821.3 C 0 769.5 0 695.1 0 628.6 L 0 395.4 C 0 328.9 0 254.5 10.6 202.7 C 28.3 107.6 107.6 28.3 202.7 10.6 C 254.5 0 328.9 0 395.4 0 Z";

pub const BACK_PATH: &str = "M440 217H572L269.600 853H149.600Z";

pub const FRONT_PATH: &str = "M452 217H584L886.400 853H754.400L678.800 694.600H345.200L402.800 574.600H622.400Z";

pub const SUN_PATH: &str = "M608 240C608 293.021 565.021 336 512 336C458.979 336 416 293.021 416 240C416 186.979 458.979 144 512 144C565.021 144 608 186.979 608 240Z";

const MARK_VIEWBOX: &str = "75.83 49.66 872.34 872.34";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WinterMarkLayer {
    Sun,
    Back,
    Front,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WinterIconThemeKey {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub dark: bool,
}

impl WinterIconThemeKey {
    pub fn from_rgba(color: RgbaColor, dark: bool) -> Self {
        let [r, g, b, _] = color.to_u8();
        Self { r, g, b, dark }
    }

    pub fn accent(self) -> RgbaColor {
        RgbaColor::rgb8(self.r, self.g, self.b)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WinterIconPalette {
    pub dark: bool,
    pub neutral: bool,
    pub plate: [String; 3],
    pub plate_hi: String,
    pub plate_lo: String,
    pub back: [String; 3],
    pub back_mid_rim: String,
    pub front: [String; 4],
    pub front_deep: String,
    pub front_rim_hi: String,
    pub front_rim_mid: String,
    pub back_shadow: String,
    pub front_shadow: String,
    pub sun: [String; 3],
    pub sun_mid_rim: String,
    pub sun_shadow: String,
}

fn wrap_hue(hue: f32) -> f32 {
    hue.rem_euclid(1.0)
}

fn hsl_hex(hue: f32, saturation: f32, lightness: f32) -> String {
    RgbaColor::from_hsl(
        Hsl {
            h: wrap_hue(hue),
            s: saturation.clamp(0.0, 1.0),
            l: lightness.clamp(0.0, 1.0),
        },
        1.0,
    )
    .to_hex_rgb()
}

pub fn theme_seed(look: &ProfileLook<'_>, dark: bool) -> Option<(RgbaColor, bool)> {
    if let Some(theme) = look.theme {
        return Some((theme.resolved(dark).accent(), dark));
    }
    if look.color.spec().is_neutral() {
        return None;
    }
    Some((look.color.spec().swatch, dark))
}

#[derive(Clone, Copy)]
struct TileParts {
    squircle: bool,
    plate: bool,
    marks: bool,
}

impl TileParts {
    const SQUIRCLE: Self = Self {
        squircle: true,
        plate: true,
        marks: true,
    };
    const FULL_BLEED: Self = Self {
        squircle: false,
        plate: true,
        marks: true,
    };
    const PLATE: Self = Self {
        squircle: false,
        plate: true,
        marks: false,
    };
    const MARKS: Self = Self {
        squircle: false,
        plate: false,
        marks: true,
    };
}

impl WinterIconPalette {
    pub fn from_theme(accent: RgbaColor, dark: bool) -> Self {
        let hsl = accent.to_hsl();
        let neutral = hsl.s < 0.06;
        let hue = hsl.h;
        let front_hue = wrap_hue(hue - 0.025);
        let deep_hue = wrap_hue(hue - 0.030);
        let sat = if neutral {
            0.0
        } else {
            hsl.s.clamp(0.22, 0.55)
        };
        let s_plate = if neutral { 0.0 } else { (sat * 0.72).min(0.36) };
        let s_front = if neutral { 0.0 } else { (sat * 1.04).min(0.50) };
        let s_dark_plate = if neutral { 0.0 } else { (sat * 0.80).min(0.42) };
        let s_dark_back = if neutral { 0.0 } else { (sat * 0.66).min(0.36) };
        let s_dark_front = if neutral { 0.0 } else { (sat * 0.94).min(0.48) };

        let (sun, sun_mid_rim, sun_shadow) = match (neutral, dark) {
            (false, false) => (
                [
                    "#F7EBCF".to_owned(),
                    "#ECCC83".to_owned(),
                    "#DCA047".to_owned(),
                ],
                "#A58040".to_owned(),
                "#6D5122".to_owned(),
            ),
            (false, true) => (
                [
                    "#FCF2CE".to_owned(),
                    "#F0CA73".to_owned(),
                    "#DE9B38".to_owned(),
                ],
                "#A67B34".to_owned(),
                "#4D3410".to_owned(),
            ),
            (true, false) => (
                [
                    "#FFFFFF".to_owned(),
                    "#E6ECF2".to_owned(),
                    "#C6CFD9".to_owned(),
                ],
                "#7D8794".to_owned(),
                "#4E5661".to_owned(),
            ),
            (true, true) => (
                [
                    "#F5F8FB".to_owned(),
                    "#D2DAE3".to_owned(),
                    "#A3AEBC".to_owned(),
                ],
                "#7E8894".to_owned(),
                "#232830".to_owned(),
            ),
        };

        if dark {
            Self {
                dark: true,
                neutral,
                plate: [
                    hsl_hex(hue, s_dark_plate, 0.14),
                    hsl_hex(hue, s_dark_plate, 0.10),
                    hsl_hex(hue, s_dark_plate, 0.06),
                ],
                plate_hi: hsl_hex(hue, s_dark_plate * 0.65, 0.30),
                plate_lo: hsl_hex(hue, s_dark_plate, 0.04),
                back: [
                    hsl_hex(hue, s_dark_back * 0.50, 0.79),
                    hsl_hex(hue, s_dark_back * 0.80, 0.56),
                    hsl_hex(hue, s_dark_back, 0.28),
                ],
                back_mid_rim: hsl_hex(hue, s_dark_back * 0.75, 0.48),
                front: [
                    hsl_hex(front_hue, s_dark_front, 0.34),
                    hsl_hex(front_hue, s_dark_front * 0.96, 0.24),
                    hsl_hex(hue, s_dark_plate * 0.90, 0.17),
                    hsl_hex(hue, s_dark_plate * 0.85, 0.14),
                ],
                front_deep: hsl_hex(deep_hue, (s_dark_front * 1.05).min(0.54), 0.10),
                front_rim_hi: hsl_hex(hue, s_dark_back * 0.50, 0.84),
                front_rim_mid: hsl_hex(hue, s_dark_back * 0.80, 0.54),
                back_shadow: hsl_hex(hue, s_dark_plate, 0.03),
                front_shadow: hsl_hex(hue, s_dark_plate, 0.02),
                sun,
                sun_mid_rim,
                sun_shadow,
            }
        } else {
            Self {
                dark: false,
                neutral,
                plate: [
                    hsl_hex(hue, s_plate, 0.83),
                    hsl_hex(hue, s_plate, 0.76),
                    hsl_hex(hue, s_plate, 0.69),
                ],
                plate_hi: hsl_hex(hue, s_plate * 0.55, 0.96),
                plate_lo: hsl_hex(hue, s_plate, 0.48),
                back: [
                    hsl_hex(hue, s_plate * 0.50, 0.97),
                    hsl_hex(hue, s_plate * 0.76, 0.89),
                    hsl_hex(hue, s_plate * 0.90, 0.76),
                ],
                back_mid_rim: hsl_hex(hue, s_plate * 0.96, 0.50),
                front: [
                    hsl_hex(front_hue, s_front, 0.27),
                    hsl_hex(front_hue, s_front * 0.96, 0.25),
                    hsl_hex(hue, s_plate * 0.94, 0.41),
                    hsl_hex(hue, s_plate * 0.88, 0.52),
                ],
                front_deep: hsl_hex(deep_hue, (s_front * 1.06).min(0.56), 0.16),
                front_rim_hi: hsl_hex(hue, s_plate * 0.65, 0.92),
                front_rim_mid: hsl_hex(hue, s_plate * 0.85, 0.62),
                back_shadow: hsl_hex(hue, s_plate * 0.98, 0.28),
                front_shadow: hsl_hex(hue, (s_front * 0.82).min(0.42), 0.17),
                sun,
                sun_mid_rim,
                sun_shadow,
            }
        }
    }

    pub fn render_svg(&self) -> String {
        self.render_svg_with_size(1024)
    }

    pub fn render_svg_with_size(&self, size: u32) -> String {
        self.render_tile(size, TileParts::SQUIRCLE)
    }

    pub fn render_full_bleed_svg(&self, size: u32) -> String {
        self.render_tile(size, TileParts::FULL_BLEED)
    }

    pub fn render_plate_svg(&self, size: u32) -> String {
        self.render_tile(size, TileParts::PLATE)
    }

    pub fn render_marks_svg(&self, size: u32) -> String {
        self.render_tile(size, TileParts::MARKS)
    }

    fn render_tile(&self, size: u32, parts: TileParts) -> String {
        let [p0, p1, p2] = &self.plate;
        let plate_hi = &self.plate_hi;
        let plate_lo = &self.plate_lo;

        let (
            glow_top,
            glow_mid,
            glow_bot,
            rim_top,
            rim_hi,
            rim_mid,
            rim_lo,
            rim_bot,
            bevel_top,
            bevel_bot,
        ) = if self.dark {
            (0.22, 0.04, 0.30, 0.52, 0.24, 0.20, 0.18, 0.42, 0.24, 0.20)
        } else {
            (0.34, 0.06, 0.16, 0.95, 0.52, 0.22, 0.45, 0.85, 0.46, 0.38)
        };

        let back_defs = self.back_defs();
        let front_defs = self.front_defs();
        let sun_defs = self.sun_defs();
        let filter_defs = self.filter_defs(true);
        let plate_body = if parts.plate {
            r##"<rect width="1024" height="1024" fill="url(#plate-bg)"/><rect width="1024" height="1024" fill="url(#plate-glow)"/>"##
        } else {
            ""
        };
        let marks_body = if parts.marks {
            [
                self.back_elements(),
                self.front_elements(),
                self.sun_elements(),
            ]
            .concat()
        } else {
            String::new()
        };
        let (group_open, rim_body) = if parts.squircle {
            (
                r##"<g clip-path="url(#tile-clip)">"##,
                format!(
                    concat!(
                        r##"<path d="{squircle}" stroke="url(#tile-inner-bevel)" stroke-width="22" filter="url(#rim-glow)"/>"##,
                        r##"<path d="{squircle}" stroke="url(#tile-rim-top)" stroke-width="8"/>"##,
                    ),
                    squircle = SQUIRCLE_PATH,
                ),
            )
        } else {
            ("<g>", String::new())
        };

        format!(
            concat!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="{size}" height="{size}" fill="none">"##,
                r##"<defs>"##,
                r##"<clipPath id="tile-clip"><path d="{squircle}"/></clipPath>"##,
                r##"<linearGradient id="plate-bg" x1="512" y1="0" x2="512" y2="1024" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="{p0}"/>"##,
                r##"<stop offset="52%" stop-color="{p1}"/>"##,
                r##"<stop offset="100%" stop-color="{p2}"/>"##,
                r##"</linearGradient>"##,
                r##"<radialGradient id="plate-glow" cx="50%" cy="6%" r="72%">"##,
                r##"<stop offset="0%" stop-color="{plate_hi}" stop-opacity="{glow_top}"/>"##,
                r##"<stop offset="55%" stop-color="{plate_hi}" stop-opacity="{glow_mid}"/>"##,
                r##"<stop offset="100%" stop-color="{plate_lo}" stop-opacity="{glow_bot}"/>"##,
                r##"</radialGradient>"##,
                r##"<linearGradient id="tile-rim-top" x1="220" y1="0" x2="800" y2="1024" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="#FFFFFF" stop-opacity="{rim_top}"/>"##,
                r##"<stop offset="22%" stop-color="#FFFFFF" stop-opacity="{rim_hi}"/>"##,
                r##"<stop offset="52%" stop-color="{plate_lo}" stop-opacity="{rim_mid}"/>"##,
                r##"<stop offset="82%" stop-color="#FFFFFF" stop-opacity="{rim_lo}"/>"##,
                r##"<stop offset="100%" stop-color="#FFFFFF" stop-opacity="{rim_bot}"/>"##,
                r##"</linearGradient>"##,
                r##"<linearGradient id="tile-inner-bevel" x1="512" y1="0" x2="512" y2="1024" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="#FFFFFF" stop-opacity="{bevel_top}"/>"##,
                r##"<stop offset="14%" stop-color="#FFFFFF" stop-opacity="0"/>"##,
                r##"<stop offset="86%" stop-color="{plate_lo}" stop-opacity="0"/>"##,
                r##"<stop offset="100%" stop-color="#FFFFFF" stop-opacity="{bevel_bot}"/>"##,
                r##"</linearGradient>"##,
                r##"{back_defs}{front_defs}{sun_defs}{filter_defs}"##,
                r##"</defs>"##,
                r##"{group_open}{plate_body}{marks_body}{rim_body}"##,
                r##"</g>"##,
                r##"</svg>"##,
            ),
            size = size,
            squircle = SQUIRCLE_PATH,
            p0 = p0,
            p1 = p1,
            p2 = p2,
            plate_hi = plate_hi,
            plate_lo = plate_lo,
            glow_top = glow_top,
            glow_mid = glow_mid,
            glow_bot = glow_bot,
            rim_top = rim_top,
            rim_hi = rim_hi,
            rim_mid = rim_mid,
            rim_lo = rim_lo,
            rim_bot = rim_bot,
            bevel_top = bevel_top,
            bevel_bot = bevel_bot,
            back_defs = back_defs,
            front_defs = front_defs,
            sun_defs = sun_defs,
            filter_defs = filter_defs,
            group_open = group_open,
            plate_body = plate_body,
            marks_body = marks_body,
            rim_body = rim_body,
        )
    }

    pub fn render_mark_layer_svg(&self, layer: WinterMarkLayer) -> String {
        let (layer_defs, layer_body) = match layer {
            WinterMarkLayer::Sun => (self.sun_defs(), self.sun_elements()),
            WinterMarkLayer::Back => (self.back_defs(), self.back_elements()),
            WinterMarkLayer::Front => (self.front_defs(), self.front_elements()),
        };
        let filter_defs = self.filter_defs(false);
        format!(
            concat!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{viewbox}" width="256" height="256" fill="none">"##,
                r##"<defs>{layer_defs}{filter_defs}</defs>"##,
                r##"{layer_body}"##,
                r##"</svg>"##,
            ),
            viewbox = MARK_VIEWBOX,
            layer_defs = layer_defs,
            filter_defs = filter_defs,
            layer_body = layer_body,
        )
    }

    fn filter_defs(&self, with_rim_glow: bool) -> String {
        let (back_op, front_op, sun_op) = if self.dark {
            (0.32, 0.42, 0.30)
        } else {
            (0.20, 0.30, 0.24)
        };
        let rim = if with_rim_glow {
            r##"<filter id="rim-glow" x="-6%" y="-6%" width="112%" height="112%"><feGaussianBlur stdDeviation="4"/></filter>"##
        } else {
            ""
        };
        format!(
            concat!(
                r##"<filter id="back-shadow" x="-12%" y="-12%" width="124%" height="132%"><feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="{back_sh}" flood-opacity="{back_op}"/></filter>"##,
                r##"<filter id="front-shadow" x="-12%" y="-12%" width="124%" height="132%"><feDropShadow dx="0" dy="18" stdDeviation="20" flood-color="{front_sh}" flood-opacity="{front_op}"/></filter>"##,
                r##"<filter id="sun-shadow" x="-18%" y="-18%" width="136%" height="144%"><feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="{sun_sh}" flood-opacity="{sun_op}"/></filter>"##,
                r##"{rim}"##,
            ),
            back_sh = self.back_shadow,
            front_sh = self.front_shadow,
            sun_sh = self.sun_shadow,
            back_op = back_op,
            front_op = front_op,
            sun_op = sun_op,
            rim = rim,
        )
    }

    fn back_defs(&self) -> String {
        let [b0, b1, b2] = &self.back;
        let mid = &self.back_mid_rim;
        let (rim_top, rim_hi, rim_bot) = if self.dark {
            (0.72, 0.36, 0.42)
        } else {
            (0.95, 0.50, 0.58)
        };
        format!(
            concat!(
                r##"<clipPath id="back-clip"><path d="{back}"/></clipPath>"##,
                r##"<linearGradient id="back-glass" x1="240" y1="422" x2="430" y2="780" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="{b0}" stop-opacity="0.96"/>"##,
                r##"<stop offset="40%" stop-color="{b1}" stop-opacity="0.86"/>"##,
                r##"<stop offset="86%" stop-color="{b2}" stop-opacity="0.78"/>"##,
                r##"<stop offset="100%" stop-color="{b2}" stop-opacity="0.80"/>"##,
                r##"</linearGradient>"##,
                r##"<linearGradient id="back-rim" x1="200" y1="422" x2="440" y2="780" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="#FFFFFF" stop-opacity="{rim_top}"/>"##,
                r##"<stop offset="35%" stop-color="#FFFFFF" stop-opacity="{rim_hi}"/>"##,
                r##"<stop offset="72%" stop-color="{mid}" stop-opacity="0.34"/>"##,
                r##"<stop offset="100%" stop-color="{b1}" stop-opacity="{rim_bot}"/>"##,
                r##"</linearGradient>"##,
            ),
            back = BACK_PATH,
            b0 = b0,
            b1 = b1,
            b2 = b2,
            mid = mid,
            rim_top = rim_top,
            rim_hi = rim_hi,
            rim_bot = rim_bot,
        )
    }

    fn back_elements(&self) -> String {
        let edge_op = if self.dark { 0.24 } else { 0.38 };
        format!(
            concat!(
                r##"<g filter="url(#back-shadow)"><path d="{back}" fill="url(#back-glass)"/></g>"##,
                r##"<g clip-path="url(#back-clip)">"##,
                r##"<path d="{back}" stroke="url(#back-rim)" stroke-width="8" stroke-linejoin="round"/>"##,
                r##"<path d="{back}" stroke="#FFFFFF" stroke-opacity="{edge_op}" stroke-width="2.5" stroke-linejoin="round"/>"##,
                r##"</g>"##,
            ),
            back = BACK_PATH,
            edge_op = edge_op,
        )
    }

    fn front_defs(&self) -> String {
        let [f0, f1, f2, f3] = &self.front;
        let deep = &self.front_deep;
        let rim_hi = &self.front_rim_hi;
        let rim_mid = &self.front_rim_mid;
        let (rim_a, rim_b, bot_hi, bot_end) = if self.dark {
            (0.62, 0.42, 0.28, 0.62)
        } else {
            (0.84, 0.58, 0.38, 0.86)
        };
        format!(
            concat!(
                r##"<clipPath id="front-clip"><path d="{front}"/></clipPath>"##,
                r##"<linearGradient id="front-glass" x1="660" y1="405" x2="480" y2="922" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="{f0}" stop-opacity="0.95"/>"##,
                r##"<stop offset="36%" stop-color="{f1}" stop-opacity="0.90"/>"##,
                r##"<stop offset="72%" stop-color="{f2}" stop-opacity="0.76"/>"##,
                r##"<stop offset="100%" stop-color="{f3}" stop-opacity="0.68"/>"##,
                r##"</linearGradient>"##,
                r##"<radialGradient id="front-depth" cx="76%" cy="32%" r="62%">"##,
                r##"<stop offset="0%" stop-color="{deep}" stop-opacity="0.55"/>"##,
                r##"<stop offset="55%" stop-color="{f1}" stop-opacity="0.18"/>"##,
                r##"<stop offset="100%" stop-color="{f3}" stop-opacity="0"/>"##,
                r##"</radialGradient>"##,
                r##"<linearGradient id="front-rim" x1="106" y1="780" x2="880" y2="460" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="{rim_hi}" stop-opacity="{rim_a}"/>"##,
                r##"<stop offset="30%" stop-color="{rim_mid}" stop-opacity="{rim_b}"/>"##,
                r##"<stop offset="60%" stop-color="{f0}" stop-opacity="0.50"/>"##,
                r##"<stop offset="100%" stop-color="{rim_mid}" stop-opacity="0.52"/>"##,
                r##"</linearGradient>"##,
                r##"<linearGradient id="front-bottom-rim" x1="512" y1="405" x2="512" y2="922" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="{rim_mid}" stop-opacity="0.52"/>"##,
                r##"<stop offset="50%" stop-color="{deep}" stop-opacity="0.20"/>"##,
                r##"<stop offset="86%" stop-color="{rim_hi}" stop-opacity="{bot_hi}"/>"##,
                r##"<stop offset="100%" stop-color="{rim_hi}" stop-opacity="{bot_end}"/>"##,
                r##"</linearGradient>"##,
            ),
            front = FRONT_PATH,
            f0 = f0,
            f1 = f1,
            f2 = f2,
            f3 = f3,
            deep = deep,
            rim_hi = rim_hi,
            rim_mid = rim_mid,
            rim_a = rim_a,
            rim_b = rim_b,
            bot_hi = bot_hi,
            bot_end = bot_end,
        )
    }

    fn front_elements(&self) -> String {
        let edge_op = if self.dark { 0.22 } else { 0.30 };
        format!(
            concat!(
                r##"<g filter="url(#front-shadow)"><path d="{front}" fill="url(#front-glass)"/></g>"##,
                r##"<g clip-path="url(#front-clip)">"##,
                r##"<path d="{front}" fill="url(#front-depth)"/>"##,
                r##"<path d="{front}" stroke="url(#front-rim)" stroke-width="9" stroke-linejoin="round"/>"##,
                r##"<path d="{front}" stroke="url(#front-bottom-rim)" stroke-width="5.5" stroke-linejoin="round"/>"##,
                r##"<path d="{front}" stroke="{rim_hi}" stroke-opacity="{edge_op}" stroke-width="2.2" stroke-linejoin="round"/>"##,
                r##"</g>"##,
            ),
            front = FRONT_PATH,
            rim_hi = self.front_rim_hi,
            edge_op = edge_op,
        )
    }

    fn sun_defs(&self) -> String {
        let [s0, s1, s2] = &self.sun;
        let mid = &self.sun_mid_rim;
        format!(
            concat!(
                r##"<clipPath id="sun-clip"><path d="{sun}"/></clipPath>"##,
                r##"<linearGradient id="sun-glass" x1="405" y1="102" x2="625" y2="400" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="{s0}" stop-opacity="0.96"/>"##,
                r##"<stop offset="40%" stop-color="{s1}" stop-opacity="0.90"/>"##,
                r##"<stop offset="80%" stop-color="{s2}" stop-opacity="0.88"/>"##,
                r##"<stop offset="100%" stop-color="{s2}" stop-opacity="0.84"/>"##,
                r##"</linearGradient>"##,
                r##"<linearGradient id="sun-rim" x1="430" y1="102" x2="594" y2="400" gradientUnits="userSpaceOnUse">"##,
                r##"<stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.96"/>"##,
                r##"<stop offset="28%" stop-color="{s0}" stop-opacity="0.65"/>"##,
                r##"<stop offset="58%" stop-color="{mid}" stop-opacity="0.34"/>"##,
                r##"<stop offset="86%" stop-color="{s1}" stop-opacity="0.58"/>"##,
                r##"<stop offset="100%" stop-color="{s0}" stop-opacity="0.85"/>"##,
                r##"</linearGradient>"##,
            ),
            sun = SUN_PATH,
            s0 = s0,
            s1 = s1,
            s2 = s2,
            mid = mid,
        )
    }

    fn sun_elements(&self) -> String {
        format!(
            concat!(
                r##"<g filter="url(#sun-shadow)"><path d="{sun}" fill="url(#sun-glass)"/></g>"##,
                r##"<g clip-path="url(#sun-clip)">"##,
                r##"<path d="{sun}" stroke="url(#sun-rim)" stroke-width="9"/>"##,
                r##"<path d="{sun}" stroke="#FFFFFF" stroke-opacity="0.45" stroke-width="2.2"/>"##,
                r##"</g>"##,
            ),
            sun = SUN_PATH,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProfileColor, ProfileTheme};

    #[test]
    fn chromatic_and_neutral_themes_produce_distinct_palettes_and_valid_svg() {
        let green = WinterIconPalette::from_theme(ProfileColor::Green.spec().swatch, false);
        let plum = WinterIconPalette::from_theme(ProfileColor::Plum.spec().swatch, false);
        let neutral = WinterIconPalette::from_theme(ProfileColor::Neutral.spec().swatch, false);
        let dark = WinterIconPalette::from_theme(ProfileColor::Green.spec().swatch, true);

        assert!(!green.neutral);
        assert!(!plum.neutral);
        assert!(neutral.neutral);
        assert_ne!(green.plate, plum.plate);
        assert_ne!(green.front, plum.front);
        assert_eq!(green.sun[0], "#F7EBCF");
        assert_eq!(neutral.sun[0], "#FFFFFF");

        let light_plate = RgbaColor::parse(&green.plate[1]).unwrap().luminance();
        let dark_plate = RgbaColor::parse(&dark.plate[1]).unwrap().luminance();
        assert!(dark_plate < light_plate);

        let svg = green.render_svg();
        assert!(svg.starts_with("<svg "));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains(SQUIRCLE_PATH));
        assert!(svg.contains(BACK_PATH));
        assert!(svg.contains(FRONT_PATH));
        assert!(svg.contains(SUN_PATH));
        assert!(svg.contains("back-glass"));
        assert!(svg.contains("front-glass"));
        assert!(svg.contains("sun-glass"));
        assert!(!svg.contains("ridge-caustic"));
        assert!(!svg.contains("sun-plate-caustic"));
    }

    #[test]
    fn mark_layer_svgs_align_to_ntp_bounds_for_all_three_layers() {
        let palette = WinterIconPalette::from_theme(ProfileColor::Blue.spec().swatch, false);
        let sun = palette.render_mark_layer_svg(WinterMarkLayer::Sun);
        let back = palette.render_mark_layer_svg(WinterMarkLayer::Back);
        let front = palette.render_mark_layer_svg(WinterMarkLayer::Front);

        for svg in [&sun, &back, &front] {
            assert!(svg.starts_with("<svg "));
            assert!(svg.ends_with("</svg>"));
            assert!(svg.contains(MARK_VIEWBOX));
            assert!(!svg.contains("tile-clip"));
        }
        assert!(sun.contains(SUN_PATH) && !sun.contains(FRONT_PATH));
        assert!(back.contains(BACK_PATH) && !back.contains(SUN_PATH));
        assert!(front.contains(FRONT_PATH) && !front.contains(SUN_PATH));
    }

    #[test]
    fn profile_look_seed_respects_neutral_preset_and_custom_themes() {
        let neutral_look = ProfileLook {
            color: ProfileColor::Neutral,
            theme: None,
        };
        assert_eq!(theme_seed(&neutral_look, false), None);

        let green_look = ProfileLook {
            color: ProfileColor::Green,
            theme: None,
        };
        assert_eq!(
            theme_seed(&green_look, false),
            Some((ProfileColor::Green.spec().swatch, false))
        );

        let custom = ProfileTheme::starting(ProfileColor::Orange.spec().swatch);
        let custom_look = ProfileLook {
            color: ProfileColor::Neutral,
            theme: Some(&custom),
        };
        assert_eq!(
            theme_seed(&custom_look, true),
            Some((custom.resolved(true).accent(), true))
        );
    }
}
