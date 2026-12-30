//! The design tokens (see DESIGN.md). Lueur has one theme, a dark one.
//!
//! The values are written in OKLCH, as the stylesheet of the Tauri versions
//! wrote them, and turned into sRGB the way a browser does, so the colours
//! did not change with the move to GPUI. Amber only ever means light; what a
//! choice applies to is neutral ink (`select`).

use gpui::{App, Global, Hsla, Rgba};

/// An `oklch(l c h / a)` colour, as the stylesheet writes it.
pub fn oklch(l: f32, c: f32, h: f32, a: f32) -> Hsla {
    let h = h.to_radians();
    let (ok_a, ok_b) = (c * h.cos(), c * h.sin());
    // OKLab to linear sRGB (Björn Ottosson's matrices, as CSS Color 4).
    let l_ = l + 0.396_337_78 * ok_a + 0.215_803_76 * ok_b;
    let m_ = l - 0.105_561_346 * ok_a - 0.063_854_17 * ok_b;
    let s_ = l - 0.089_484_18 * ok_a - 1.291_485_5 * ok_b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3;
    let b = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    // Linear to gamma-encoded sRGB, clipped to the gamut as a browser does.
    let encode = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.003_130_8 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    Rgba {
        r: encode(r),
        g: encode(g),
        b: encode(b),
        a,
    }
    .into()
}

/// A neutral grey `oklch(l 0 0 / a)`: white, black and what is laid over
/// other colours.
fn grey(l: f32, a: f32) -> Hsla {
    oklch(l, 0.0, 0.0, a)
}

/// A grey of the room: a neutral with a trace of the filament's warmth
/// (`oklch(l 0.006 75 / a)`), too little to read as a colour, enough that
/// the window does not look like a default dark theme.
fn warm(l: f32, a: f32) -> Hsla {
    oklch(l, 0.006, 75.0, a)
}

/// The colours of the window.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_2: Hsla,
    pub surface_hover: Hsla,
    pub sunken: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub text: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub ink: Hsla,
    pub ink_hover: Hsla,
    pub on_ink: Hsla,
    pub glow: Hsla,
    pub glow_text: Hsla,
    pub glow_soft: Hsla,
    /// The amber of something running.
    pub active: Hsla,
    pub active_text: Hsla,
    pub active_soft: Hsla,
    /// The neutral ink of a target or a selection.
    pub select: Hsla,
    pub ok: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub material: Hsla,
    pub material_hover: Hsla,
    pub separator: Hsla,
    pub focus: Hsla,
    /// A raised control held down: one step under the ground it stands on.
    pub surface_pressed: Hsla,
    /// The ink button held down.
    pub ink_pressed: Hsla,
    /// The lit top edge of a raised control.
    pub highlight: Hsla,
    /// The navigation column, frosted over the room's light.
    pub sidebar_material: Hsla,
    /// The daylight behind a curtain drawn as a window, from the top of the
    /// sky to the horizon: it is light, so it may be warm.
    pub sky_high: Hsla,
    pub sky_mid: Hsla,
    pub sky_low: Hsla,
    /// A slat of the shutter in front of it, from its lit edge to its shaded
    /// one, and the gap under it.
    pub slat_high: Hsla,
    pub slat_low: Hsla,
    pub slat_gap: Hsla,
}

impl Theme {
    pub fn dark() -> Self {
        Theme {
            bg: warm(0.205, 1.0),
            surface: warm(0.24, 1.0),
            surface_2: warm(0.26, 1.0),
            surface_hover: warm(0.29, 1.0),
            sunken: warm(0.18, 1.0),
            line: warm(0.31, 1.0),
            line_strong: warm(0.4, 1.0),
            text: warm(0.95, 1.0),
            text_2: warm(0.77, 1.0),
            text_3: warm(0.66, 1.0),
            ink: grey(0.93, 1.0),
            ink_hover: grey(1.0, 1.0),
            on_ink: grey(0.2, 1.0),
            glow: oklch(0.8, 0.14, 72.0, 1.0),
            glow_text: oklch(0.83, 0.13, 75.0, 1.0),
            glow_soft: oklch(0.8, 0.14, 72.0, 0.16),
            active: oklch(0.8, 0.14, 72.0, 1.0),
            active_text: oklch(0.83, 0.13, 75.0, 1.0),
            active_soft: oklch(0.8, 0.14, 72.0, 0.14),
            select: grey(0.9, 1.0),
            ok: oklch(0.76, 0.13, 150.0, 1.0),
            danger: oklch(0.72, 0.16, 27.0, 1.0),
            danger_soft: oklch(0.72, 0.16, 27.0, 0.15),
            material: warm(0.24, 1.0),
            material_hover: warm(0.29, 1.0),
            separator: grey(1.0, 0.07),
            focus: oklch(0.8, 0.14, 72.0, 1.0),
            surface_pressed: warm(0.215, 1.0),
            ink_pressed: grey(0.84, 1.0),
            highlight: grey(1.0, 0.07),
            sidebar_material: warm(0.18, 0.78),
            sky_high: oklch(0.52, 0.075, 252.0, 1.0),
            sky_mid: oklch(0.72, 0.05, 15.0, 1.0),
            sky_low: oklch(0.87, 0.085, 75.0, 1.0),
            slat_high: warm(0.5, 1.0),
            slat_low: warm(0.38, 1.0),
            slat_gap: warm(0.24, 1.0),
        }
    }
}

impl Global for Theme {}

/// The theme in use.
pub fn theme(cx: &App) -> &Theme {
    cx.global::<Theme>()
}

/// Sizes and spaces of the stylesheet (`--s-*`, `--r-*`, `--t-*`), in pixels
/// at a 16px root.
pub mod size {
    pub const S1: f32 = 4.0;
    pub const S2: f32 = 8.0;
    pub const S3: f32 = 12.0;
    pub const S4: f32 = 16.0;
    pub const S5: f32 = 20.0;
    pub const S6: f32 = 28.0;
    pub const R_SM: f32 = 5.0;
    pub const R_MD: f32 = 8.0;
    pub const R_LG: f32 = 14.0;
    pub const T_XS: f32 = 12.0;
    pub const T_SM: f32 = 13.0;
    pub const T_MD: f32 = 14.0;
    pub const T_LG: f32 = 16.0;
    pub const T_XL: f32 = 30.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: Hsla) -> [u8; 3] {
        let c = c.to_rgb();
        [c.r, c.g, c.b].map(|x| (x * 255.0).round() as u8)
    }

    /// The same sRGB a browser computes for these stylesheet values.
    #[test]
    fn oklch_matches_the_browser() {
        assert_eq!(rgb(grey(1.0, 1.0)), [255, 255, 255]);
        assert_eq!(rgb(grey(0.0, 1.0)), [0, 0, 0]);
        assert_eq!(rgb(grey(0.31, 1.0)), [0x30, 0x30, 0x30]);
        // A grey of the room leans to the filament, by a hair.
        let [r, g, b] = rgb(warm(0.31, 1.0));
        assert!(r >= g && g > b && r - b <= 6, "{r} {g} {b}");
        // An amber: red over green over blue, as the eye expects.
        let [r, g, b] = rgb(oklch(0.76, 0.15, 70.0, 1.0));
        assert!(r > g && g > b, "{r} {g} {b}");
    }
}
