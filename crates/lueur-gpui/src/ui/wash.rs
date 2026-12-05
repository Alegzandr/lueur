//! The hover fill of a control, fading in and out. GPUI's own `.hover()`
//! changes a fill at once; this is a layer laid inside the control, under
//! its words, that follows the pointer itself and takes 140 ms to come and
//! go (DESIGN.md: 140 ms for state changes). Held down, the control shows
//! its pressed fill, so the layer steps aside.

use crate::ui::motion;
use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, IntoElement, LayoutId, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Position, Style, Window, fill, px, relative,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long the fill takes to come or go.
const FADE: Duration = Duration::from_millis(140);

/// What the layer remembers from one frame to the next.
#[derive(Default)]
struct Seen {
    over: bool,
    /// How strong the fill was when the pointer last came or went, so a
    /// pointer that leaves halfway fades out from there.
    from: f32,
    changed: Option<Instant>,
    pressed: Rc<Cell<bool>>,
}

impl Seen {
    /// How strong the fill is at `now`, from 0 to 1, and whether it is
    /// still changing.
    fn level(&self, now: Instant, still: bool) -> (f32, bool) {
        let target = if self.over { 1.0 } else { 0.0 };
        let Some(changed) = self.changed else {
            return (target, false);
        };
        let done = now.duration_since(changed).as_secs_f32() / FADE.as_secs_f32();
        if still || done >= 1.0 {
            return (target, false);
        }
        (
            motion::between(self.from, target, gpui::ease_in_out(done)),
            true,
        )
    }

    /// Notes whether the pointer is over the control at `now`.
    fn note(&mut self, over: bool, now: Instant, still: bool) {
        if self.over != over {
            self.from = self.level(now, still).0;
            self.over = over;
            self.changed = Some(now);
        }
    }
}

/// The layer itself: it fills the control it is a child of.
pub struct HoverWash {
    id: ElementId,
    color: Hsla,
    radius: f32,
}

/// A hover fill of `color` for the control this is the first child of,
/// with the control's inner corner `radius`. It takes the place of
/// `.hover(|s| s.bg(color))`.
pub fn hover_wash(id: impl Into<ElementId>, color: Hsla, radius: f32) -> HoverWash {
    HoverWash {
        id: id.into(),
        color,
        radius,
    }
}

impl IntoElement for HoverWash {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for HoverWash {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // Out of the control's flow, over its whole face.
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.inset.top = px(0.0).into();
        style.inset.left = px(0.0).into();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        _cx: &mut App,
    ) -> Hitbox {
        // A hitbox of its own tells whether the pointer is over the
        // control and nothing stands in front; it takes no click away.
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let Some(id) = id else { return };
        let over = hitbox.is_hovered(window);
        let now = Instant::now();
        let still = motion::still();
        let (level, moving, pressed) = window.with_element_state::<Seen, _>(id, |seen, _| {
            let mut seen = seen.unwrap_or_default();
            seen.note(over, now, still);
            let (level, moving) = seen.level(now, still);
            ((level, moving, seen.pressed.clone()), seen)
        });
        if level > 0.0 && !pressed.get() {
            window
                .paint_quad(fill(bounds, self.color.opacity(level)).corner_radii(px(self.radius)));
        }
        if moving {
            window.request_animation_frame();
        }

        // Draw again when the pointer comes or goes, and when the control
        // is held down or let go.
        let moved = hitbox.clone();
        window.on_mouse_event(move |_: &MouseMoveEvent, _, window, _| {
            if moved.is_hovered(window) != over {
                window.refresh();
            }
        });
        let (held, down) = (pressed.clone(), hitbox.clone());
        window.on_mouse_event(move |_: &MouseDownEvent, _, window, _| {
            if down.is_hovered(window) && !held.get() {
                held.set(true);
                window.refresh();
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, _, window, _| {
            if pressed.get() {
                pressed.set(false);
                window.refresh();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fill_comes_and_goes_from_where_it_was() {
        let start = Instant::now();
        let mut seen = Seen::default();
        // Nothing has happened: no fill, nothing moving.
        assert_eq!(seen.level(start, false), (0.0, false));
        // The pointer comes: halfway through, the fill is half there.
        seen.note(true, start, false);
        let (half, moving) = seen.level(start + FADE / 2, false);
        assert!((half - 0.5).abs() < 0.01 && moving, "{half}");
        assert_eq!(seen.level(start + FADE, false), (1.0, false));
        // It leaves halfway: the fill goes down from that half, not from full.
        let mut seen = Seen::default();
        seen.note(true, start, false);
        seen.note(false, start + FADE / 2, false);
        assert!((seen.from - 0.5).abs() < 0.01);
        assert_eq!(seen.level(start + FADE * 2, false), (0.0, false));
    }

    #[test]
    fn under_reduced_motion_the_fill_is_there_at_once() {
        let start = Instant::now();
        let mut seen = Seen::default();
        seen.note(true, start, true);
        assert_eq!(seen.level(start, true), (1.0, false));
    }
}
