//! A window whose shutter is pulled up and down: an upright slider that
//! looks like what it moves. What hangs from the top is what the curtain
//! covers, so how far it is open is seen before it is read. Dragging, a click
//! anywhere on it, and the keys of any slider move it.

use super::motion;
use super::slider::{Dragged, OnChange, Track, snap_to, steer};
use crate::theme::{Theme, size};
use crate::ui::{icon, pressable};
use gpui::{
    AnimationExt, App, Background, Bounds, Div, ElementId, Hsla, MouseButton, Orientation, Pixels,
    SharedString, Stateful, Window, black, canvas, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use std::rc::Rc;

/// The bar at the foot of the shutter, which the pointer pulls.
const RAIL: f32 = 12.0;
/// From one slat to the next.
const SLAT: f32 = 14.0;
/// The window's frame, its border included.
const FRAME: f32 = 6.0;
/// The shadow the shutter casts on the light under it.
const SHADOW: f32 = 18.0;
/// The openings a drag stops at, in hundredths.
const STEP: f32 = 1.0;

/// How far the rail travels in a window `height` high, frame included.
fn run(height: f32) -> f32 {
    (height - 2.0 * FRAME - RAIL).max(1.0)
}

/// How far down the rail of a shutter `opening` hundredths open stands.
fn drop_of(opening: f32, height: f32) -> f32 {
    (1.0 - opening.clamp(0.0, 100.0) / 100.0) * run(height)
}

/// The opening that brings the rail's middle to `y`, measured from the top
/// of the frame, on a step.
fn opening_at(y: f32, height: f32) -> f32 {
    let down = ((y - FRAME - RAIL / 2.0) / run(height)).clamp(0.0, 1.0);
    snap_to((1.0 - down) * 100.0, 0.0, 100.0, STEP)
}

/// How far from the rail's middle a press at `y` takes hold of it, or `None`
/// for one elsewhere on the window. Held by its edge the rail stays put:
/// brought to the pointer, it would move the motor by a few hundredths.
fn hold(y: f32, opening: f32, height: f32) -> Option<f32> {
    let off = y - (FRAME + drop_of(opening, height) + RAIL / 2.0);
    (off.abs() <= RAIL / 2.0 + 2.0).then_some(off)
}

/// A fill going from `high` down to `low`.
fn fall(high: Hsla, low: Hsla) -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(high, 0.0),
        linear_color_stop(low, 1.0),
    )
}

/// The shutter, as high as the glass and pulled up out of it by whoever
/// places it: slats that catch the light, and the rail with its grip.
fn shutter(glass: f32, theme: &Theme) -> Div {
    let slats = (0..(glass / SLAT).ceil() as usize).map(|n| {
        div()
            .absolute()
            .left_0()
            .right_0()
            // Counted from the rail, as they roll down with it.
            .bottom(px(RAIL + n as f32 * SLAT))
            .h(px(SLAT))
            .border_b_1()
            .border_color(theme.slat_gap)
            .bg(fall(theme.slat_high, theme.slat_low))
    });
    let shadow = black().opacity(0.4);
    div()
        .absolute()
        .left_0()
        .right_0()
        .h(px(glass))
        .children(slats)
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(-SHADOW))
                .h(px(SHADOW))
                .bg(fall(shadow, shadow.opacity(0.0))),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(RAIL))
                .flex()
                .items_center()
                .justify_center()
                .border_t_1()
                .border_color(theme.text_3)
                .bg(theme.slat_high)
                .child(div().w(px(36.0)).h(px(4.0)).rounded_full().bg(theme.text)),
        )
}

/// The window alone, `height` high and as wide as its column: daylight, and
/// the shutter as far down as `opening` says, which slides there when it
/// changes. A star marks the level of `favorite`. With no daylight and no
/// shutter, in a dashed frame, while nobody knows where it is.
pub fn shade(
    id: &ElementId,
    opening: Option<u8>,
    favorite: Option<u8>,
    height: f32,
    theme: &Theme,
) -> Div {
    let frame = div()
        .relative()
        .w_full()
        .h(px(height))
        .flex_none()
        .rounded(px(size::R_MD + 2.0))
        .border_1();
    let Some(opening) = opening else {
        return frame
            .border_dashed()
            .border_color(theme.line_strong)
            .bg(theme.sunken)
            .flex()
            .items_center()
            .justify_center()
            .child(icon("blinds", 28.0, false, theme.text_3));
    };
    let glass = height - 2.0 * FRAME;
    let top = move |opening: f32| px(drop_of(opening, height) - run(height));
    let to = f32::from(opening);
    let hung = shutter(glass, theme);
    let hung = match motion::travel(id, u64::from(opening)) {
        None => hung.top(top(to)).into_any_element(),
        Some(travel) => {
            let from = travel.from as f32;
            let (name, animation) = motion::animation(id, travel);
            hung.with_animation(name, animation, move |hung, t| {
                hung.top(top(motion::between(from, to, t)))
            })
            .into_any_element()
        }
    };
    let star = favorite.map(|p| {
        let mark = 20.0;
        let middle = drop_of(f32::from(p), height) + RAIL / 2.0;
        div()
            .absolute()
            .right(px(6.0))
            .top(px((middle - mark / 2.0).clamp(4.0, glass - mark - 4.0)))
            .size(px(mark))
            .rounded_full()
            .bg(black().opacity(0.6))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("star", 12.0, true, theme.text))
    });
    let pane = |high, low| div().flex_1().bg(fall(high, low));
    frame
        .border_color(theme.line_strong)
        .bg(theme.surface_hover)
        .shadow(super::lit_edge(theme))
        .p(px(FRAME - 1.0))
        .child(
            div()
                .relative()
                .size_full()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(pane(theme.sky_high, theme.sky_mid))
                .child(pane(theme.sky_mid, theme.sky_low))
                // The upright between the two panes of glass.
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(relative(0.5))
                        .ml(px(-2.0))
                        .w(px(4.0))
                        .bg(theme.surface_hover),
                )
                .child(hung)
                .children(star),
        )
}

/// [`shade`] as a control: `on_change` gets the opening asked for, and `shown`
/// is how the one it has reads.
#[allow(clippy::too_many_arguments)]
pub fn shade_slider(
    id: impl Into<ElementId>,
    label: SharedString,
    shown: SharedString,
    opening: u8,
    favorite: Option<u8>,
    height: f32,
    on_change: impl Fn(u8, &mut Window, &mut App) + 'static,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    let value = f32::from(opening);
    let on_change: OnChange = Rc::new(move |v, window, cx| {
        let to = v.round().clamp(0.0, 100.0) as u8;
        if to != opening {
            on_change(to, window, cx);
        }
    });
    let track = window.use_keyed_state(
        ElementId::Name(SharedString::from(format!("{id}-track"))),
        cx,
        |_, _| Track::default(),
    );
    // Where the rail is held, from its middle.
    let held = window.use_keyed_state(
        ElementId::Name(SharedString::from(format!("{id}-held"))),
        cx,
        |_, _| 0.0_f32,
    );
    let place = |y: Pixels, bounds: Bounds<Pixels>| {
        (
            f32::from(y - bounds.origin.y),
            f32::from(bounds.size.height),
        )
    };
    let (store, drag_id) = (track.clone(), id.clone());
    let pressed = held.clone();
    let (click, drag) = (on_change.clone(), on_change.clone());
    let area = div()
        .id(ElementId::Name(SharedString::from(format!("{id}-area"))))
        .relative()
        .cursor_row_resize()
        .child(shade(&id, Some(opening), favorite, height, theme))
        .child(
            canvas(
                move |bounds, _, cx| store.update(cx, |t, _| t.0 = Some(bounds)),
                |_, _, _, _| {},
            )
            // Over the window: left where it falls, it would lie under it and
            // read every press as one above the glass.
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .on_mouse_down(MouseButton::Left, move |e, window, cx| {
            let Some(bounds) = track.read(cx).0 else {
                return;
            };
            let (y, height) = place(e.position.y, bounds);
            let on_rail = hold(y, value, height);
            pressed.update(cx, |held, _| *held = on_rail.unwrap_or(0.0));
            if on_rail.is_none() {
                click(opening_at(y, height), window, cx);
            }
        })
        .on_drag(Dragged(id.clone()), |_, _, _, cx| cx.new(|_| gpui::Empty))
        .on_drag_move::<Dragged>(move |e, window, cx| {
            if e.drag(cx).0 == drag_id {
                let (y, height) = place(e.event.position.y, e.bounds);
                drag(opening_at(y - *held.read(cx), height), window, cx);
            }
        });
    steer(
        pressable(id, theme),
        label,
        shown,
        value,
        (0.0, 100.0, STEP),
        on_change,
    )
    .aria_orientation(Orientation::Vertical)
    // The focus ring stands around the window, without moving it.
    .p(px(2.0))
    .rounded(px(size::R_MD + 4.0))
    .child(area)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_the_window_is_the_opening_that_brings_the_rail_there() {
        let height = 200.0;
        for opening in 0..=100 {
            let middle = FRAME + drop_of(opening as f32, height) + RAIL / 2.0;
            assert_eq!(opening_at(middle, height), opening as f32);
        }
        // The top is open, the bottom closed, and past them too.
        assert_eq!(opening_at(-50.0, height), 100.0);
        assert_eq!(opening_at(0.0, height), 100.0);
        assert_eq!(opening_at(height, height), 0.0);
        assert_eq!(opening_at(900.0, height), 0.0);
    }

    #[test]
    fn a_rail_held_by_its_edge_does_not_move() {
        let height = 200.0;
        let middle = FRAME + drop_of(47.0, height) + RAIL / 2.0;
        for y in [middle - 6.0, middle, middle + 5.0] {
            let off = hold(y, 47.0, height).unwrap();
            assert_eq!(opening_at(y - off, height), 47.0);
        }
        assert_eq!(hold(middle + 20.0, 47.0, height), None);
    }
}
