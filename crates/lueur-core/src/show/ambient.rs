//! The shows that need no music: the colours, the sunset, the sea and the
//! candle.

use super::colour::{
    SHORTEST_WAY, blend, clean_blend, curve, even, from_hsv, hsv, hue_step, output, pace_through,
    palette_at, ramp,
};
use super::palettes::{COMBOS, EMBER, FLAME, OCEAN, SUNSET};
use super::{CLOCK_WRAP, ShowSettings, Step};
use crate::color::{BulbOutput, Rgb};
use crate::stage::Fixture;
use std::f32::consts::TAU;
use std::sync::LazyLock;

/// Seconds the colour show takes through all its combinations and back to
/// the first. A whole number of these fits in the show's clock, so the loop
/// never jumps when the clock goes back to zero.
pub(super) const LOOP_SECS: f32 = 240.0;
/// Seconds for the colours to drift across the lights and back, so the
/// lights do not all keep the same distance apart round the wheel.
const DRIFT_SECS: f32 = 60.0;
/// How far the drift carries the colours, as a share of the room. Small
/// enough that the drift never moves a light faster than the show carries
/// it forward: a sway that outran the flow would make each light step back
/// and forth, pausing on a colour and then rushing on.
const DRIFT: f32 = 0.05;

/// Seconds the colour show takes round the whole wheel when a bulb plays it
/// by itself, at its natural pace.
const WHEEL_SECS: f32 = 60.0;
/// The hues it glides through on the way round. A bulb blends two of them
/// straight across, so they must stay close enough not to wash out.
const WHEEL_STEPS: usize = 12;
/// How much of the wheel lies between the leftmost light and the rightmost:
/// neighbours stay close enough that their light still mixes on the walls.
const WHEEL_SPREAD: f32 = 1.0 / 3.0;

/// Where light `i` of `n` sits, spreading the room over `width`.
fn spread(i: usize, n: usize, width: f32) -> f32 {
    if n > 1 {
        i as f32 * width / n as f32
    } else {
        0.0
    }
}

/// A repeatable pseudo-random value in -1..=1 for a lattice point.
fn hash(seed: u32, i: i32) -> f32 {
    let mut h = seed ^ (i as u32).wrapping_mul(0x9e37_79b9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / (1u32 << 23) as f32 - 1.0
}

/// Smooth noise in about -1..=1: random values at whole numbers, joined by
/// a Catmull-Rom curve, so it never stops dead the way an eased step does.
/// Organic movement, and no two seeds ever fall into step.
pub(super) fn noise(seed: u32, x: f32) -> f32 {
    let i = x.floor() as i32;
    let f = x - x.floor();
    let p0 = hash(seed, i - 1);
    let p1 = hash(seed, i);
    let p2 = hash(seed, i + 1);
    let p3 = hash(seed, i + 2);
    let v = p1
        + 0.5
            * f
            * (p2 - p0
                + f * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + f * (3.0 * (p1 - p2) + p3 - p0)));
    v.clamp(-1.0, 1.0)
}

/// A seed of its own for each light and each kind of movement.
fn seed(light: usize, channel: u32) -> u32 {
    (light as u32).wrapping_mul(0x2c1b_3c6d) ^ channel.wrapping_mul(0x297a_2d39)
}

/// The colour show: a combination of colours that go well together, laid
/// across the lights playing it, left to right, flowing on into the next
/// without pausing (see [`spectrum`]). `place` is where the light stands
/// among them, 0 at the left to 1 at the right.
pub(super) fn rainbow(t: f32, place: f32, bright: f32) -> BulbOutput {
    let rgb = spectrum(t, place);
    output(rgb, bright * even(rgb))
}

/// The colour show as a bulb plays it by itself once Lueur has quit: round
/// the whole wheel at an even level, a light further right starting further
/// round. The combinations need Lueur to lay them across the room; the
/// wheel is what a bulb's own app calls a rainbow.
pub(super) fn rainbow_loop(place: f32, bright: f32, pace: f32) -> Vec<Step> {
    let ms = (WHEEL_SECS * 1000.0 / pace / WHEEL_STEPS as f32).round() as u32;
    (0..WHEEL_STEPS)
        .map(|k| {
            let turn = WHEEL_SPREAD * place.clamp(0.0, 1.0) + k as f32 / WHEEL_STEPS as f32;
            let rgb = from_hsv(360.0 * turn, 1.0, 1.0);
            Step {
                output: output(rgb, bright * even(rgb)),
                ms,
            }
        })
        .collect()
}

/// The colour show's colour at time `t` for a light at `place` (0 at the
/// left of the lights playing it, 1 at the right): the combination of the
/// moment laid across the lights, drifting gently from side to side.
fn spectrum(t: f32, place: f32) -> Rgb {
    let combo = combo_at(t);
    let x = (1.0 - 2.0 * DRIFT) * place + DRIFT * (1.0 + (TAU * t / DRIFT_SECS).sin());
    let at = x.clamp(0.0, 1.0) * 2.0;
    let k = (at.floor() as usize).min(1);
    clean_blend(combo[k], combo[k + 1], at - k as f32)
}

/// The combination of the moment, at time `t`.
///
/// Every colour flows through its place in each combination without
/// stopping there: a curve through them all, at an even pace round the
/// wheel. A light that paused on each colour and then hurried to the next
/// would look like a slideshow, one colour after another, however softly
/// each change was faded. A colour only slows where it turns back round the
/// wheel, as it must to turn smoothly: the show goes from the warm colours
/// to the cool ones and back the way that avoids the yellow-greens.
fn combo_at(t: f32) -> [Rgb; 3] {
    let track = &*TRACK;
    let n = COMBOS.len();
    let t = t.rem_euclid(LOOP_SECS);
    let i = (0..n).rev().find(|&i| track.start[i] <= t).unwrap_or(0);
    let s = (t - track.start[i]) / track.secs[i];
    let (prev, next) = ((i + n - 1) % n, (i + 1) % n);
    std::array::from_fn(|k| {
        let glide = |j: usize| (track.step[j][k], track.secs[j]);
        let (m0, m1) = (
            pace_through(glide(prev), glide(i)),
            pace_through(glide(i), glide(next)),
        );
        curve(track.hsv[i][k], glide(i), m0, m1, s)
    })
}

/// The colour show's path through the combinations, worked out once.
struct Track {
    /// Hue, saturation and value of each colour of each combination.
    hsv: Vec<[(f32, f32, f32); 3]>,
    /// How far each colour goes to its place in the next combination: hue
    /// round the wheel the way [`clean_blend`] would take, saturation and
    /// value.
    step: Vec<[[f32; 3]; 3]>,
    /// Seconds from each combination to the next.
    secs: Vec<f32>,
    /// When the show reaches each combination, in seconds into the loop.
    start: Vec<f32>,
}

/// Each glide takes as long as its colours have to travel, so the show
/// moves round the wheel at an even pace: a short hop does not crawl and a
/// long one does not rush.
static TRACK: LazyLock<Track> = LazyLock::new(|| {
    let n = COMBOS.len();
    let hsv: Vec<[(f32, f32, f32); 3]> = COMBOS.iter().map(|c| c.map(hsv)).collect();
    let step: Vec<[[f32; 3]; 3]> = (0..n)
        .map(|i| {
            std::array::from_fn(|k| {
                let ((ha, sa, va), (hb, sb, vb)) = (hsv[i][k], hsv[(i + 1) % n][k]);
                [hue_step(ha, hb), sb - sa, vb - va]
            })
        })
        .collect();
    // A glide whose colours barely move still takes a moment, so the
    // combination it reaches has time to be seen.
    let way: Vec<f32> = step
        .iter()
        .map(|s| (s.iter().map(|d| d[0].abs()).sum::<f32>() / 3.0).max(SHORTEST_WAY))
        .collect();
    let total: f32 = way.iter().sum();
    let secs: Vec<f32> = way.iter().map(|w| LOOP_SECS * w / total).collect();
    let start = secs
        .iter()
        .scan(0.0, |at, s| {
            let here = *at;
            *at += s;
            Some(here)
        })
        .collect();
    Track {
        hsv,
        step,
        secs,
        start,
    }
});

/// Where each light stands across the room, 0 at the left to 1 at the right.
///
/// Half its real position, half its rank: lights that stand close stay close
/// in colour, yet a cluster never shares one colour while a lone light far
/// off takes the rest of the gradient. Every step along the room is a step
/// along the spectrum.
pub(super) fn places(fixtures: &[Fixture]) -> Vec<f32> {
    let n = fixtures.len();
    if n < 2 {
        return vec![0.5; n];
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| fixtures[a].x.total_cmp(&fixtures[b].x).then(a.cmp(&b)));
    let lo = fixtures[order[0]].x;
    let width = fixtures[order[n - 1]].x - lo;
    let mut out = vec![0.0; n];
    for (rank, &i) in order.iter().enumerate() {
        let by_rank = rank as f32 / (n - 1) as f32;
        let by_x = if width > 1e-3 {
            (fixtures[i].x - lo) / width
        } else {
            by_rank
        };
        out[i] = 0.5 * (by_rank + by_x);
    }
    out
}

/// The sunset: each light wanders through the warm colours at its own pace,
/// and swells and settles slowly, like the sky as clouds pass.
///
/// The wander only hurries a light a little or holds it back a little: one
/// that could cancel the sky's own drift sat on a colour for seconds, then
/// caught up in a rush, and the eye saw one colour, then the next.
pub(super) fn sunset(t: f32, i: usize, n: usize, bright: f32) -> BulbOutput {
    let pos = t / 14.0 + spread(i, n, 1.6) + 0.3 * noise(seed(i, 1), t / 23.0);
    let rgb = palette_at(SUNSET, pos);
    let swell = 0.86 + 0.14 * noise(seed(i, 2), t / 9.0);
    output(rgb, bright * swell * even(rgb))
}

/// The sunset as a bulb plays it by itself: through the warm colours, one
/// every 14 seconds on average at the natural pace, swelling and settling as
/// it goes. A light further right starts further along, as in the show.
///
/// Each glide takes as long as its hue has to travel, so the bulb moves
/// round the wheel at an even pace: given the same time each, it crawled
/// through the short glides and rushed the long ones, and each change of
/// pace read as a new colour arriving.
pub(super) fn sunset_loop(place: f32, bright: f32, pace: f32) -> Vec<Step> {
    let n = SUNSET.len();
    let start = (place.clamp(0.0, 1.0) * 1.6).round() as usize;
    let colour = |k: usize| SUNSET[(start + k) % n];
    // The way into each step, from the one before it.
    let way: Vec<f32> = (0..n)
        .map(|k| {
            let (from, to) = (hsv(colour(k + n - 1)).0, hsv(colour(k)).0);
            hue_step(from, to).abs().max(SHORTEST_WAY)
        })
        .collect();
    let total: f32 = way.iter().sum();
    let lap = 14_000.0 * n as f32 / pace;
    (0..n)
        .map(|k| {
            let rgb = colour(k);
            let swell = if k % 2 == 0 { 1.0 } else { 0.86 };
            Step {
                output: output(rgb, bright * swell * even(rgb)),
                ms: (lap * way[k] / total).round() as u32,
            }
        })
        .collect()
}

/// The sea as a bulb plays it by itself: a swell every 7.5 seconds at the
/// natural pace, lifting the light to teal and sinking it to a deep blue,
/// one crest greener than the next. A light further right is a swell
/// behind, so the waves still roll across the room.
pub(super) fn ocean_loop(place: f32, bright: f32, pace: f32) -> Vec<Step> {
    // Trough, crest, trough, crest: what each leg glides to, and how high.
    let legs = [
        (OCEAN[0], 0.5),
        (OCEAN[2], 1.0),
        (OCEAN[1], 0.5),
        (OCEAN[3], 1.0),
    ];
    let ms = (3_750.0 / pace).round() as u32;
    let start = 2 * place.clamp(0.0, 1.0).round() as usize;
    (0..legs.len())
        .map(|k| {
            let (rgb, level) = legs[(start + k) % legs.len()];
            Step {
                output: output(rgb, bright * level * even(rgb)),
                ms,
            }
        })
        .collect()
}

/// The sea: a swell rolls through the room from one light to the next,
/// never quite regular. Each crest lifts the light and turns it to teal;
/// each trough sinks it to a deep blue. The tide slowly drifts the whole
/// sea bluer or greener.
pub(super) fn ocean(t: f32, i: usize, n: usize, bright: f32) -> BulbOutput {
    let lag = if n > 1 { 0.9 / n as f32 } else { 0.0 };
    let phase = t / 7.5 - i as f32 * lag + 0.3 * noise(seed(i, 3), t / 11.0);
    let wave = 0.5 - 0.5 * (TAU * phase).cos();
    let tide = 0.5 + 0.5 * noise(seed(0, 4), t / 40.0);
    let rgb = ramp(OCEAN, 0.7 * wave + 0.3 * tide);
    let level = 0.5 + 0.5 * wave;
    output(rgb, bright * level * even(rgb))
}

/// A candle as a bulb plays it by itself: a flame that wavers, never twice
/// the same way in a row. Shallower than the show's, which can duck it for
/// a draught: the bulb plays it with no guard to hold a deep dip back, so
/// every move stays too small to count as a flash. A light further right
/// starts further into the loop, so the flames do not move together.
pub(super) fn candle_loop(place: f32, bright: f32) -> Vec<Step> {
    const STEPS: usize = 16;
    let mut rng = XorShift(0x2545_f491);
    let legs: Vec<(f32, u32)> = (0..STEPS)
        .map(|_| (0.92 + 0.08 * rng.next(), 250 + (250.0 * rng.next()) as u32))
        .collect();
    let start = (place.clamp(0.0, 1.0) * (STEPS / 2) as f32).round() as usize;
    (0..STEPS)
        .map(|k| {
            let (level, ms) = legs[(start + k) % STEPS];
            let warmth = ((level - 0.45) / 0.55).clamp(0.0, 1.0);
            Step {
                output: output(blend(EMBER, FLAME, warmth), level * bright),
                ms,
            }
        })
        .collect()
}

/// A small, fast, deterministic random source: enough for a flame.
#[derive(Debug, Clone, Copy)]
struct XorShift(u32);

impl XorShift {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// A candle per light: a warm flame that wavers on its own.
///
/// A real flame has three movements, and each is here: a slow sway, a fast
/// shallow flutter, and now and then a draught that ducks it hard and lets
/// it climb back. A dimmer flame is a redder one, so colour follows level.
/// A faint shared draught keeps the candles feeling like one room.
#[derive(Debug, Clone)]
pub struct Candle {
    flames: Vec<Flame>,
    rng: XorShift,
    t: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct Flame {
    /// How deep the current draught pulls the flame down, 0..=1.
    gust: f32,
    /// Where the draught is heading; it decays back to calm.
    gust_target: f32,
}

impl Candle {
    pub fn new(n: usize) -> Self {
        Candle {
            flames: vec![Flame::default(); n],
            rng: XorShift(0x9e37_79b9),
            t: 0.0,
        }
    }

    /// Advance by `dt` seconds.
    pub fn frame(&mut self, settings: &ShowSettings, dt: f32) -> Vec<BulbOutput> {
        // Draughts per second, per flame: one every quarter of a minute or so.
        const GUSTS: f32 = 0.07;
        // How fast the flame follows a draught, per second.
        const GUST_FOLLOW: f32 = 8.0;
        self.t = (self.t + dt) % CLOCK_WRAP;
        let t = self.t;
        let bright = settings.bright();
        let room = 0.025 * noise(seed(0, 10), t * 0.5);
        let rng = &mut self.rng;
        self.flames
            .iter_mut()
            .enumerate()
            .map(|(i, f)| {
                if rng.next() < GUSTS * dt {
                    f.gust_target = f.gust_target.max(0.31 + 0.31 * rng.next());
                }
                f.gust_target *= (-dt * 2.8).exp();
                // The flame bows to a draught over a tenth of a second or
                // so, as a real one does. Taken in a single frame, the dip
                // was a step a bulb showed as a blink, all the coarser on a
                // bulb that cannot fade between frames.
                f.gust += (f.gust_target - f.gust) * (1.0 - (-dt * GUST_FOLLOW).exp());

                let sway = 0.06 * noise(seed(i, 11), t * 1.1);
                // A draught makes the flame flutter harder as well as dip.
                let flutter = (0.035 + 0.12 * f.gust) * noise(seed(i, 12), t * 8.0);
                let level = (0.86 + sway + flutter + room - f.gust).clamp(0.2, 1.0);
                let warmth = ((level - 0.45) / 0.55).clamp(0.0, 1.0);
                output(blend(EMBER, FLAME, warmth), level * bright)
            })
            .collect()
    }
}
