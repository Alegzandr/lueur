//! Colour helpers the shows share: a bulb output at a level, an even
//! brightness round the wheel, and blends that go round it.

use crate::color::{BulbOutput, MAX_BRIGHT, MIN_BRIGHT, Rgb, full_chroma};

/// A bulb output for a colour at a 0..=1 brightness.
pub(crate) fn output(rgb: Rgb, level: f32) -> BulbOutput {
    let pct = (level.clamp(0.0, 1.0) * 100.0).round() as u8;
    BulbOutput::Color {
        rgb: full_chroma(rgb),
        bright: pct.clamp(MIN_BRIGHT, MAX_BRIGHT),
    }
}

/// How much to dim a colour so it looks as bright as the others.
///
/// A bulb drives every hue at the same power, but a full yellow or green
/// reads far brighter than a full blue. Holding the light ones back a little
/// keeps a show's level steady as it travels round the wheel; blue, the
/// darkest, plays at exactly the brightness asked for.
pub(crate) fn even(rgb: Rgb) -> f32 {
    const PULL: f32 = 0.3;
    let c = full_chroma(rgb);
    let y = (0.2126 * f32::from(c.r) + 0.7152 * f32::from(c.g) + 0.0722 * f32::from(c.b)) / 255.0;
    (1.0 - PULL * y) / (1.0 - PULL * 0.0722)
}

/// Hue (degrees), saturation and value of a colour.
pub(super) fn hsv(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

pub(super) fn from_hsv(h: f32, s: f32, v: f32) -> Rgb {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb::new(to(r), to(g), to(b))
}

/// The yellow-green no glide may pass through, in degrees: the middle of the
/// sickly hues, chartreuse to lime.
const SICKLY_HUE: f32 = 95.0;

/// Blend two colours by `t` along the hue circle, the short way round.
/// Mixing in RGB would pass through grey between opposite colours; going
/// round the wheel keeps every step as vivid as the ends.
pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let (ha, sa, va) = hsv(a);
    let (hb, sb, vb) = hsv(b);
    // A grey end has no hue of its own: borrow the other's.
    let (ha, hb) = match (sa < 0.05, sb < 0.05) {
        (true, false) => (hb, hb),
        (false, true) => (ha, ha),
        _ => (ha, hb),
    };
    let mut dh = hb - ha;
    if dh > 180.0 {
        dh -= 360.0;
    } else if dh < -180.0 {
        dh += 360.0;
    }
    from_hsv(ha + dh * t, sa + (sb - sa) * t, va + (vb - va) * t)
}

/// Blend two colours by `t` round the hue circle the way that steers clear
/// of the yellow-greens: the short way, unless that passes through them.
pub(super) fn clean_blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let (ha, sa, va) = hsv(a);
    let (hb, sb, vb) = hsv(b);
    let dh = hue_step(ha, hb);
    let t = t.clamp(0.0, 1.0);
    from_hsv(ha + dh * t, sa + (sb - sa) * t, va + (vb - va) * t)
}

/// How far round the wheel, in degrees, from hue `a` to hue `b` the way
/// [`clean_blend`] goes: the short way, unless that passes through the
/// yellow-greens. Negative is backwards round the wheel.
pub(super) fn hue_step(a: f32, b: f32) -> f32 {
    let mut dh = (b - a + 180.0).rem_euclid(360.0) - 180.0;
    let to_sickly = (SICKLY_HUE - a).rem_euclid(360.0);
    let crosses = if dh >= 0.0 {
        to_sickly < dh
    } else {
        to_sickly > 360.0 + dh
    };
    if crosses {
        dh -= 360.0 * dh.signum();
    }
    dh
}

/// The colour at `pos` round a looping palette (1.0 = one colour further on,
/// on average), moving at an even pace round the wheel and never stopping on
/// a colour: each glide takes as long as its hue has to travel, and the
/// curve flows through every colour of the palette instead of turning a
/// corner there. A straight blend from colour to colour, each in the same
/// time, crawled through the short glides and rushed the long ones, and the
/// eye read every change of pace as a new colour arriving.
pub(super) fn palette_at(colors: &[Rgb], pos: f32) -> Rgb {
    let n = colors.len();
    let hsv: Vec<_> = colors.iter().map(|&c| hsv(c)).collect();
    let step: Vec<[f32; 3]> = (0..n)
        .map(|i| {
            let ((ha, sa, va), (hb, sb, vb)) = (hsv[i], hsv[(i + 1) % n]);
            [hue_step(ha, hb), sb - sa, vb - va]
        })
        .collect();
    let way: Vec<f32> = step.iter().map(|s| s[0].abs().max(SHORTEST_WAY)).collect();
    let total: f32 = way.iter().sum();
    let mut at = pos.rem_euclid(n as f32) * total / n as f32;
    let mut i = 0;
    while i + 1 < n && at >= way[i] {
        at -= way[i];
        i += 1;
    }
    let glide = |j: usize| (step[j], way[j]);
    let (prev, next) = ((i + n - 1) % n, (i + 1) % n);
    curve(
        hsv[i],
        glide(i),
        pace_through(glide(prev), glide(i)),
        pace_through(glide(i), glide(next)),
        at / way[i],
    )
}

/// The least time, in degrees of hue, a glide between two colours is given:
/// one that barely moves round the wheel still takes a moment, so the colour
/// it reaches has time to be seen.
pub(super) const SHORTEST_WAY: f32 = 15.0;

/// A glide from one colour to the next: how far it goes in hue, saturation
/// and value, and how long it takes, in any unit of time.
pub(super) type Glide = ([f32; 3], f32);

/// The pace through the colour between glide `a` and glide `b`, per unit of
/// time: nil where the colour turns back round the wheel, and otherwise held
/// near the slower of the two (their harmonic mean), so the curve never
/// overshoots a colour and then has to stop to wait.
pub(super) fn pace_through(a: Glide, b: Glide) -> [f32; 3] {
    [0, 1, 2].map(|c| {
        let (da, db) = (a.0[c] / a.1, b.0[c] / b.1);
        if da * db > 0.0 {
            2.0 * da * db / (da + db)
        } else {
            0.0
        }
    })
}

/// The colour `s` (0..=1) of the way along `glide` from `start` (hue,
/// saturation, value), leaving at pace `m0` and arriving at pace `m1`: a
/// cubic Hermite curve, so a colour leaves each point at the pace it arrived
/// and the speed never changes with a jolt.
pub(super) fn curve(
    start: (f32, f32, f32),
    glide: Glide,
    m0: [f32; 3],
    m1: [f32; 3],
    s: f32,
) -> Rgb {
    let (step, secs) = glide;
    let s = s.clamp(0.0, 1.0);
    let (s2, s3) = (s * s, s * s * s);
    let h10 = s3 - 2.0 * s2 + s;
    let h01 = 3.0 * s2 - 2.0 * s3;
    let h11 = s3 - s2;
    let v: [f32; 3] =
        std::array::from_fn(|c| h10 * secs * m0[c] + h01 * step[c] + h11 * secs * m1[c]);
    let (h, sat, val) = start;
    from_hsv(
        h + v[0],
        (sat + v[1]).clamp(0.0, 1.0),
        (val + v[2]).clamp(0.0, 1.0),
    )
}

/// The colour at `x` (0..=1) along a palette that does not loop.
pub(super) fn ramp(colors: &[Rgb], x: f32) -> Rgb {
    let pos = x.clamp(0.0, 1.0) * (colors.len() - 1) as f32;
    let i = (pos.floor() as usize).min(colors.len() - 2);
    blend(colors[i], colors[i + 1], pos - i as f32)
}
