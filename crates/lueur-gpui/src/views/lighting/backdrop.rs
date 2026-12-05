//! The two backdrops under the window: behind Lighting, a pool of light
//! per light where it stands, in the colour it was last sent; behind the
//! other pages, the light of the room as its lights make it now.
//!
//! The pools are worked out in `glow.rs` and stepped once per frame the
//! screen shows. GPUI has no blur filter, so the room's photographs are
//! blurred ahead of time (`assets/modes/soft/`, see `SOFT` below) and only
//! their light is kept here: a small image the GPU stretches over the top of
//! the window with bilinear filtering.

use super::glow;
use super::model::{Doing, Look, Room, kelvin_rgb, seen_from, tint_rgb};
use crate::state::{Lueur, View};
use crate::theme::{Theme, theme};
use gpui::{
    Animation, AnimationExt, Bounds, Context, Corners, Entity, Hsla, ImgResourceLoader,
    IntoElement, Pixels, Render, RenderImage, Resource, SharedString, Task, Window, div,
    ease_in_out, point, prelude::*, px, relative, size,
};
use lueur_shell::runner::Glow;
use lueur_shell::service;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What a zone's pool shows on screen, eased toward what its light shows.
struct Pool {
    rgb: [f32; 3],
    level: f32,
    x: f32,
    y: f32,
}

pub struct GlowBackdrop {
    lueur: Entity<Lueur>,
    shown: HashMap<String, Pool>,
    /// When the pools started to come in, for their arrival.
    born: Instant,
    last: Instant,
    /// The backdrop's size at the last frame: the page's, not the window's.
    size: (f32, f32),
    /// True while something moves: each frame the screen shows steps the
    /// pools and asks for the next one. Once they rest, nothing is drawn
    /// until the lights change again.
    animating: bool,
    /// The glow as last worked out, and for which page size.
    image: Option<(Arc<RenderImage>, (f32, f32))>,
    /// Glow images replaced since the last paint, to free on the GPU.
    stale: Rc<RefCell<Vec<Arc<RenderImage>>>>,
    /// The dither laid over the glow (see `glow::noise`).
    noise: Arc<RenderImage>,
}

/// BGRA pixels as an image GPUI draws.
fn bgra_image(w: u32, h: u32, pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buffer = image::RgbaImage::from_raw(w, h, pixels)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

impl GlowBackdrop {
    pub fn new(lueur: Entity<Lueur>, cx: &mut Context<Self>) -> Self {
        // A change to the lights wakes the pools; once still, they cost
        // nothing until the next one.
        cx.observe(&lueur, |this, lueur, cx| {
            if lueur.read(cx).view == View::Lighting {
                this.wake(cx);
            } else {
                // Shown again later, the glow comes in again.
                this.born = Instant::now();
            }
        })
        .detach();
        let mut this = GlowBackdrop {
            lueur,
            shown: HashMap::new(),
            born: Instant::now(),
            last: Instant::now(),
            size: (0.0, 0.0),
            animating: false,
            image: None,
            stale: Rc::default(),
            noise: bgra_image(glow::NOISE_SIDE, glow::NOISE_SIDE, glow::noise())
                .expect("the dither tile has its own size"),
        };
        this.wake(cx);
        this
    }

    fn wake(&mut self, cx: &mut Context<Self>) {
        if !self.animating {
            self.animating = true;
            self.last = Instant::now();
        }
        cx.notify();
    }

    /// Ease every pool toward what its light shows. True while something
    /// still moves or an effect plays.
    fn step(&mut self, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        let still = cx.reduce_motion();
        let l = self.lueur.read(cx);
        if l.view != View::Lighting || cx.windows().is_empty() {
            return false;
        }
        let room = Room::of(l);
        let running = l.status.running;
        // The frames the effects last sent, read as they go out.
        let glows: HashMap<String, Vec<Glow>> = if running {
            service::light_glows()
        } else {
            HashMap::new()
        };
        let mut moving = self.arrival() < 1.0;
        let mut seen = Vec::new();
        let screen = l.config.room.screen;
        for light in l.config.room.lights.iter().filter(|x| room.bound(&x.id)) {
            let (u, v) = seen_from(&screen, light);
            let (sx, sy) = (
                (0.5 + u * 0.32).clamp(0.06, 0.94),
                (0.5 + v * 0.22).clamp(0.18, 0.85),
            );
            let driven = room.driven(&light.id);
            let zones: Vec<([u8; 3], f32)> = if driven {
                glows
                    .get(&light.id)
                    .map(|g| {
                        g.iter()
                            .map(|g| {
                                let rgb = g
                                    .rgb
                                    .unwrap_or_else(|| kelvin_rgb(g.kelvin.unwrap_or(2700)));
                                (rgb, f32::from(g.bright) / 100.0)
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            } else if room.on(&light.id) {
                let s = room.state(&light.id);
                vec![(tint_rgb(s.tint), f32::from(s.bright) / 100.0)]
            } else {
                Vec::new()
            };
            let n = zones.len() as f32;
            for (j, (rgb, level)) in zones.into_iter().enumerate() {
                let key = format!("{}/{j}", light.id);
                // A light with several zones spreads them side by side.
                let x = sx + (j as f32 - (n - 1.0) / 2.0) * 0.05;
                let target = rgb.map(f32::from);
                let pool = self.shown.entry(key.clone()).or_insert(Pool {
                    rgb: target,
                    level: 0.0,
                    x,
                    y: sy,
                });
                // A frame swells in quickly and ebbs a little slower: the beat
                // still shows, but a pool never flashes on screen.
                // Set by hand, it fades gently. Reduced motion only drifts.
                let tau = if still {
                    1.5
                } else if driven {
                    if level > pool.level { 0.06 } else { 0.15 }
                } else {
                    0.35
                };
                let k = 1.0 - (-dt / tau).exp();
                for (c, t) in pool.rgb.iter_mut().zip(target) {
                    *c += (t - *c) * k;
                }
                pool.level += (level - pool.level) * k;
                if (level - pool.level).abs() > 0.002
                    || pool
                        .rgb
                        .iter()
                        .zip(target)
                        .any(|(c, t)| (c - t).abs() > 0.5)
                {
                    moving = true;
                }
                pool.x = x;
                pool.y = sy;
                seen.push(key);
            }
        }
        // Lights turned off or stopped fade out rather than vanish.
        self.shown.retain(|key, pool| {
            if seen.contains(key) {
                return true;
            }
            pool.level *= (-dt / 0.35).exp();
            moving = true;
            pool.level >= 0.01
        });
        moving || running
    }

    /// The glow comes in gently when the page opens.
    fn arrival(&self) -> f32 {
        let t = (self.born.elapsed().as_secs_f32() / 0.6).min(1.0);
        1.0 - (1.0 - t).powi(3)
    }
}

impl Render for GlowBackdrop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // One step per frame the screen shows, at its own rate (60, 144,
        // 240 Hz…), timed by what really elapsed; the next frame is asked
        // for only while something still moves.
        if self.animating {
            if self.step(cx) {
                window.request_animation_frame();
            } else {
                self.animating = false;
            }
        }
        // Soft, as a room at night (`--backdrop`).
        let (strength, saturation) = (0.7, 1.15);
        let (w, h) = if self.size.0 > 0.0 {
            self.size
        } else {
            let size = window.viewport_size();
            (f32::from(size.width), f32::from(size.height))
        };
        let this = cx.entity().downgrade();
        let known = self.size;
        let measure = gpui::canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if (size.0 - known.0).abs() > 0.5 || (size.1 - known.1).abs() > 0.5 {
                    let _ = this.update(cx, |b, cx| {
                        b.size = size;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        // Worked out again only when something moved or the page changed size;
        // otherwise the last glow is drawn as it was.
        let fresh = self.image.as_ref().is_some_and(|(_, at)| *at == (w, h));
        if self.animating || !fresh {
            let pools: Vec<glow::Pool> = self
                .shown
                .values()
                .map(|p| glow::Pool {
                    x: p.x,
                    y: p.y,
                    rgb: p.rgb,
                    level: p.level,
                })
                .collect();
            let (tw, th) = glow::image_size(w, h);
            let pixels = glow::render(
                &pools,
                (w, h),
                (tw, th),
                strength * self.arrival(),
                saturation,
            );
            if let Some(image) = bgra_image(tw, th, pixels)
                && let Some((old, _)) = self.image.replace((image, (w, h)))
            {
                self.stale.borrow_mut().push(old);
            }
        }
        let glow_image = self.image.as_ref().map(|(i, _)| i.clone());
        // Where light reaches, the only place the dither goes: the rest of
        // the page stays perfectly plain.
        let lit: Vec<(f32, f32, f32)> = self
            .shown
            .values()
            .filter(|p| p.level > 0.0)
            .map(|p| {
                glow::reach_square(
                    &glow::Pool {
                        x: p.x,
                        y: p.y,
                        rgb: p.rgb,
                        level: p.level,
                    },
                    (w, h),
                )
            })
            .collect();
        let noise = self.noise.clone();
        let stale = self.stale.clone();
        let paint = gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if let Some(image) = glow_image {
                    let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
                    // The dither, one tile pixel to one screen pixel, where
                    // light reaches. Tiles sit on one grid for the whole
                    // page, so two pools' squares never show a seam.
                    let side = glow::NOISE_SIDE as f32 / window.scale_factor();
                    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let cols = (bw / side).ceil() as i32;
                    let rows = (bh / side).ceil() as i32;
                    for row in 0..rows {
                        for col in 0..cols {
                            let (tx, ty) = (col as f32 * side, row as f32 * side);
                            let touched = lit.iter().any(|&(l, t, s)| {
                                tx < l + s && tx + side > l && ty < t + s && ty + side > t
                            });
                            if !touched {
                                continue;
                            }
                            let tile = Bounds::new(
                                point(px(ox + tx), px(oy + ty)),
                                size(px(side), px(side)),
                            );
                            let _ = window.paint_image(
                                bounds,
                                tile,
                                Corners::default(),
                                noise.clone(),
                                0,
                                false,
                            );
                        }
                    }
                }
                // The glow images this one replaced are no longer drawn.
                for old in stale.borrow_mut().drain(..) {
                    let _ = window.drop_image(old);
                }
            },
        )
        .absolute()
        .size_full();
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(measure)
            .child(paint)
    }
}

/// How much of the window's height the room's light reaches from the top
/// before it is gone: the cards further down stand on plain ground.
const REACH: f32 = 0.48;

/// How opaque the brightest white of a photograph is at the top of the
/// window, before `CONTRAST` holds it back. A dim room (the night light)
/// shows by this alone; a bright one is held back further.
const STRENGTH: f32 = 0.6;

/// The contrast the faintest text (`text_3`) keeps over the brightest place
/// of the backdrop, as WCAG counts it. The titles and the headings, in
/// `text`, keep far more.
const CONTRAST: f32 = 4.6;

/// The share of a photograph, from its top, that the backdrop shows: the
/// wall and the lamps, not the floor under them.
const ROWS: f32 = 0.75;

/// How much of a light set by hand's colour the neutral room takes.
const TINT: f32 = 0.45;

/// The blurred copy of a room photograph, `modes/soft/` beside `modes/`.
///
/// Each is its photograph brought down to 128 × 80 pixels and blurred until
/// no shape in it can be told (a Gaussian of 10 pixels, a twelfth of its
/// width), kept without loss so that no block of a codec shows once it is
/// stretched over the window:
///
/// ```text
/// ffmpeg -i modes/NAME.webp \
///   -vf "scale=128:80:flags=area,gblur=sigma=10:steps=6,format=rgb24" \
///   -c:v libwebp -lossless 1 modes/soft/NAME.webp
/// ```
fn soft(picture: &str) -> SharedString {
    match picture.rsplit_once('/') {
        Some((folder, name)) => format!("{folder}/soft/{name}").into(),
        None => format!("soft/{picture}").into(),
    }
}

fn rgb_of(colour: Hsla) -> [f32; 3] {
    let c = colour.to_rgb();
    [c.r, c.g, c.b]
}

/// The relative luminance of an sRGB colour, as WCAG counts contrast.
fn luminance(rgb: [f32; 3]) -> f32 {
    let [r, g, b] = rgb.map(|c| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The brightest the backdrop may make the ground for `text_3` to keep
/// `CONTRAST` over it.
fn ceiling(theme: &Theme) -> f32 {
    (luminance(rgb_of(theme.text_3)) + 0.05) / CONTRAST - 0.05
}

/// The light of a blurred photograph (`photo`, BGRA, `pw` × `ph`), as BGRA
/// pixels with straight alpha to lay over the `ground`, and their size.
///
/// Only light is kept: a place is as opaque as it is bright, so the dark
/// shapes of the room (the television, the sideboard) leave the ground
/// plain instead of staining it. The light is whole at the top and fades
/// down to nothing along a smooth curve, level at both ends, so no line
/// shows where it stops. The whole picture is then dimmed until its
/// brightest place leaves the ground under `ceiling`.
///
/// The image is drawn without its outermost pixels (see `stretched`), so the
/// fade ends on the last row but one.
fn spill(
    photo: &[u8],
    (pw, ph): (u32, u32),
    tint: Option<[u8; 3]>,
    ground: [f32; 3],
    ceiling: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    if pw < 3 || ph < 4 || photo.len() < (pw * ph * 4) as usize {
        return None;
    }
    let rows = ((ph as f32 * ROWS).round() as u32).clamp(4, ph);
    let tint = tint.map(|t| t.map(|c| f32::from(c) / 255.0));
    let mut texels = Vec::with_capacity((pw * rows) as usize);
    for y in 0..rows {
        let t = ((y as f32 - 0.5) / (rows as f32 - 2.5)).clamp(0.0, 1.0);
        let fade = 1.0 - t * t * (3.0 - 2.0 * t);
        for x in 0..pw {
            let i = ((y * pw + x) * 4) as usize;
            let mut rgb = [photo[i + 2], photo[i + 1], photo[i]].map(|c| f32::from(c) / 255.0);
            // GPUI has no colour blend mode: the colour of a light set by
            // hand is mixed into the neutral room.
            if let Some(tint) = tint {
                for (c, t) in rgb.iter_mut().zip(tint) {
                    *c += (t - *c) * TINT;
                }
            }
            let brightness = rgb[0].max(rgb[1]).max(rgb[2]);
            texels.push((rgb, STRENGTH * fade * brightness));
        }
    }
    // The ground under the brightest place, with the light dimmed to `gain`.
    // GPUI lays an image over the ground by its alpha on the sRGB values.
    let brightest = |gain: f32| {
        texels
            .iter()
            .map(|&(rgb, a)| {
                let a = a * gain;
                luminance([0, 1, 2].map(|k| ground[k] + (rgb[k] - ground[k]) * a))
            })
            .fold(0.0f32, f32::max)
    };
    let mut gain = 1.0;
    if brightest(gain) > ceiling {
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..16 {
            let mid = (low + high) / 2.0;
            if brightest(mid) > ceiling {
                high = mid;
            } else {
                low = mid;
            }
        }
        gain = low;
    }
    let mut out = Vec::with_capacity(texels.len() * 4);
    for (rgb, a) in texels {
        let [r, g, b] = rgb.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8);
        let alpha = ((a * gain).clamp(0.0, 1.0) * 255.0).round() as u8;
        out.extend_from_slice(&[b, g, r, alpha]);
    }
    Some((pw, rows, out))
}

/// Paints `image` stretched over `bounds`, all but its outermost pixels.
///
/// The GPU filters between the centres of neighbouring pixels, and at an
/// image's very edge its neighbour is whatever lies beside it in the atlas.
/// Stretched this far, that half pixel would be a visible strip, so the
/// image is laid one pixel wider than `bounds` on every side and cut there.
/// GPUI rounds the cut to whole pixels of the image: one whole pixel is
/// exact.
fn stretched(bounds: Bounds<Pixels>, image: Arc<RenderImage>, window: &mut Window) {
    let frame = image.size(0);
    let (iw, ih) = (
        u32::from(frame.width) as f32,
        u32::from(frame.height) as f32,
    );
    if iw <= 2.0 || ih <= 2.0 {
        return;
    }
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let (tx, ty) = (bw / (iw - 2.0), bh / (ih - 2.0));
    let whole = Bounds::new(
        point(bounds.origin.x - px(tx), bounds.origin.y - px(ty)),
        size(px(bw + 2.0 * tx), px(bh + 2.0 * ty)),
    );
    let _ = window.paint_image(bounds, whole, Corners::default(), image, 0, false);
}

/// One look of the room shown, so a new one dissolves in over it.
struct Layer {
    id: u64,
    look: Look,
    /// Its light, once its photograph is read.
    image: Option<Arc<RenderImage>>,
}

pub struct RoomBackdrop {
    lueur: Entity<Lueur>,
    layers: Vec<Layer>,
    next: u64,
    /// The images of looks no longer shown, to free on the GPU.
    stale: Rc<RefCell<Vec<Arc<RenderImage>>>>,
    /// The dither laid over the light (see `glow::noise`).
    noise: Arc<RenderImage>,
    _settle: Option<Task<()>>,
}

impl RoomBackdrop {
    pub fn new(lueur: Entity<Lueur>, cx: &mut Context<Self>) -> Self {
        cx.observe(&lueur, |this, _, cx| this.follow(cx)).detach();
        let mut this = RoomBackdrop {
            lueur,
            layers: Vec::new(),
            next: 0,
            stale: Rc::default(),
            noise: bgra_image(glow::NOISE_SIDE, glow::NOISE_SIDE, glow::noise())
                .expect("the dither tile has its own size"),
            _settle: None,
        };
        this.follow(cx);
        this
    }

    /// The look most of the lights share, the dark room when there are
    /// none.
    fn look(&self, cx: &Context<Self>) -> Look {
        let l = self.lueur.read(cx);
        let room = Room::of(l);
        let looks: Vec<Look> = l
            .config
            .bindings
            .iter()
            .map(|b| Look::of(&room.doing_of(&b.light_id)))
            .collect();
        let mut best: Option<(&Look, usize)> = None;
        for look in &looks {
            let n = looks.iter().filter(|o| o.key == look.key).count();
            if best.is_none_or(|(_, m)| n > m) {
                best = Some((look, n));
            }
        }
        best.map_or_else(|| Look::of(&Doing::Off), |(l, _)| l.clone())
    }

    /// Stops showing the layers before `id`.
    fn retire(&mut self, id: u64) {
        let mut stale = self.stale.borrow_mut();
        self.layers.retain_mut(|layer| {
            if layer.id >= id {
                return true;
            }
            stale.extend(layer.image.take());
            false
        });
    }

    /// A new look dissolves in while the one before dissolves out, which
    /// goes once the new one is whole.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let look = self.look(cx);
        if self.layers.last().is_some_and(|l| l.look.key == look.key) {
            return;
        }
        // Only the look shown last stays under the new one.
        let last = self.layers.last().map_or(0, |l| l.id);
        self.retire(last);
        self.next += 1;
        let id = self.next;
        self.layers.push(Layer {
            id,
            look,
            image: None,
        });
        if cx.reduce_motion() {
            self.retire(id);
        } else if self.layers.len() > 1 {
            self._settle = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(720))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.retire(id);
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }
}

impl Render for RoomBackdrop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme: Theme = *theme(cx);
        let (ground, ceiling) = (rgb_of(theme.bg), ceiling(&theme));
        // A look's light is worked out once, when its photograph is read.
        for layer in self.layers.iter_mut().filter(|l| l.image.is_none()) {
            let source = Resource::Embedded(soft(layer.look.picture));
            if let Some(Ok(photo)) = window.use_asset::<ImgResourceLoader>(&source, cx) {
                let frame = photo.size(0);
                layer.image = photo
                    .as_bytes(0)
                    .and_then(|bytes| {
                        spill(
                            bytes,
                            (u32::from(frame.width), u32::from(frame.height)),
                            layer.look.tint,
                            ground,
                            ceiling,
                        )
                    })
                    .and_then(|(w, h, pixels)| bgra_image(w, h, pixels));
            }
        }
        let n = self.layers.len();
        let newest = self.layers.last().map_or(0, |l| l.id);
        let layers: Vec<_> = self
            .layers
            .iter()
            .enumerate()
            .map(|(i, layer)| {
                let image = layer.image.clone();
                let light = div().absolute().inset_0().child(
                    gpui::canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            if let Some(image) = image {
                                stretched(bounds, image, window);
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                );
                if n < 2 {
                    return light.into_any_element();
                }
                // The two lights are see-through, so the old one leaves as
                // the new one comes: left whole under it, it would go all
                // at once when the dissolve ends.
                let coming = i + 1 == n;
                light
                    .with_animation(
                        (if coming { "room-in" } else { "room-out" }, newest),
                        Animation::new(Duration::from_millis(700)).with_easing(ease_in_out),
                        move |d, t| d.opacity(if coming { t } else { 1.0 - t }),
                    )
                    .into_any_element()
            })
            .collect();
        // The light spans few of the 256 levels a screen shows: the same
        // dither as over the glow scatters its steps.
        let noise = self.noise.clone();
        let stale = self.stale.clone();
        let dither = gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let side = glow::NOISE_SIDE as f32 / window.scale_factor();
                let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                let cols = (f32::from(bounds.size.width) / side).ceil() as i32;
                let rows = (f32::from(bounds.size.height) / side).ceil() as i32;
                for row in 0..rows {
                    for col in 0..cols {
                        let tile = Bounds::new(
                            point(px(ox + col as f32 * side), px(oy + row as f32 * side)),
                            size(px(side), px(side)),
                        );
                        let _ = window.paint_image(
                            bounds,
                            tile,
                            Corners::default(),
                            noise.clone(),
                            0,
                            false,
                        );
                    }
                }
                // The looks no longer shown are no longer drawn.
                for old in stale.borrow_mut().drain(..) {
                    let _ = window.drop_image(old);
                }
            },
        )
        .absolute()
        .size_full();
        // From the window's top edge and its left one, under the navigation
        // too.
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(relative(REACH))
            .overflow_hidden()
            .children(layers)
            .child(dither)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUND: [f32; 3] = [0.09, 0.09, 0.09];

    /// A photograph of one colour, 16 × 12, as BGRA.
    fn plain(rgb: [u8; 3]) -> Vec<u8> {
        [rgb[2], rgb[1], rgb[0], 255].repeat(16 * 12)
    }

    #[test]
    fn the_soft_copy_sits_beside_its_photograph() {
        assert_eq!(soft("modes/relax.webp").as_ref(), "modes/soft/relax.webp");
    }

    #[test]
    fn every_look_has_its_soft_copy() {
        use gpui::AssetSource;
        let photographs = crate::assets::Assets.list("modes/").unwrap();
        let mut seen = 0;
        for path in photographs.iter().filter(|p| !p.contains("/soft/")) {
            let soft = soft(path);
            assert!(
                crate::assets::Assets.load(&soft).unwrap().is_some(),
                "{soft}"
            );
            seen += 1;
        }
        assert!(seen > 0);
    }

    #[test]
    fn a_bright_room_is_held_under_the_ceiling() {
        let ceiling = 0.025;
        let (w, h, light) = spill(&plain([255, 255, 255]), (16, 12), None, GROUND, ceiling)
            .expect("a photograph this size has light");
        assert_eq!((w, h), (16, 9));
        let top = f32::from(light[3]) / 255.0;
        assert!(top > 0.0 && top < STRENGTH, "held back: {top}");
        let lit = luminance(GROUND.map(|g| g + (1.0 - g) * top));
        assert!(lit <= ceiling + 0.001, "{lit}");
    }

    #[test]
    fn the_light_is_gone_by_the_last_rows_and_darkness_shows_nothing() {
        let (w, h, light) =
            spill(&plain([255, 160, 60]), (16, 12), None, GROUND, 1.0).expect("light");
        let alpha = |row: u32| light[((row * w) * 4 + 3) as usize];
        assert!(alpha(0) > alpha(h / 2) && alpha(h / 2) > 0);
        assert_eq!((alpha(h - 2), alpha(h - 1)), (0, 0));
        let (_, _, dark) = spill(&plain([0, 0, 0]), (16, 12), None, GROUND, 1.0).expect("light");
        assert!(dark.chunks(4).all(|p| p[3] == 0));
    }
}
