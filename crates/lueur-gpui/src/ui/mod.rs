//! Shared controls. Each is reachable with Tab, works
//! with Enter or Space, draws an amber focus ring only for the keyboard, and
//! tells assistive technology what it is and what state it is in.

pub mod choice;
pub mod input;
pub mod motion;
pub mod scroll;
pub mod shade;
pub mod slider;
pub mod wash;

pub use choice::{choice, segmented, select};
pub use input::{InputEvent, TextInput};
pub use scroll::{SmoothScroll, SmoothScrollY};
pub use shade::{shade, shade_slider};
pub use slider::slider;
pub use wash::hover_wash;

use crate::theme::{Theme, size, theme};
use gpui::{
    AnimationExt, AnyElement, AnyView, App, BoxShadow, ClickEvent, Context, Div, ElementId,
    FontWeight, Hsla, IntoElement, Render, Role, SharedString, Stateful, Svg, Window, div,
    prelude::*, px, svg,
};

/// A glyph from `assets/icons`, in the colour of the text around it unless
/// `color` says otherwise. Filled is for the one thing chosen among its
/// siblings (the current page in the sidebar); small glyphs are a step
/// heavier so their strokes keep their weight.
pub fn icon(name: &str, px_size: f32, filled: bool, color: Hsla) -> Svg {
    let weight = if filled {
        "fill"
    } else if px_size <= 12.0 {
        "bold"
    } else {
        "regular"
    };
    svg()
        .path(SharedString::from(format!("icons/{name}-{weight}.svg")))
        .size(px(px_size))
        .flex_none()
        .text_color(color)
}

/// The base of every pressable control: focusable, reachable with Tab, an
/// amber ring when the keyboard reaches it.
pub fn pressable(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    let focus = theme.focus;
    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .focus_visible(move |s| s.border_2().border_color(focus))
}

/// The lit top edge of a raised control: one pixel of light inside its
/// upper border, as on a key seen from above.
pub fn lit_edge(theme: &Theme) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(1.0), theme.highlight).inset()]
}

/// The name of a control's hover layer, from the control's own.
pub fn wash_id(id: &ElementId) -> ElementId {
    ElementId::Name(SharedString::from(format!("{id}-wash")))
}

/// A button: `primary` is the ink one a page leads with. Held down, it
/// sinks: a darker fill, and the raised one loses its lit edge.
pub fn button(
    id: impl Into<ElementId>,
    label: SharedString,
    primary: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, hover, pressed, fg) = if primary {
        (theme.ink, theme.ink_hover, theme.ink_pressed, theme.on_ink)
    } else {
        (
            theme.surface_2,
            theme.surface_hover,
            theme.surface_pressed,
            theme.text,
        )
    };
    let id: ElementId = id.into();
    // The hover fill lies inside the border, when there is one.
    let inner = if primary {
        size::R_MD
    } else {
        size::R_MD - 1.0
    };
    let wash = hover_wash(wash_id(&id), hover, inner);
    pressable(id, theme)
        .role(Role::Button)
        .aria_label(label.clone())
        .h(px(28.0))
        .px(px(size::S3))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(size::S2))
        .rounded(px(size::R_MD))
        .bg(bg)
        .when(!primary, |d| {
            d.border_1()
                .border_color(theme.line)
                .shadow(lit_edge(theme))
        })
        .active(move |s| s.bg(pressed).shadow(Vec::new()))
        .text_color(fg)
        .text_size(px(size::T_MD))
        .font_weight(FontWeight::MEDIUM)
        .child(wash)
        .child(label)
        .on_click(on_click)
}

/// An on/off switch with its name for screen readers. On is amber: a light
/// that is on is light. The state is also told by the knob's side, and the
/// knob slides there when the state changes.
pub fn switch(
    id: impl Into<ElementId>,
    label: SharedString,
    on: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    // The track is 34 by 20 with a 2px edge, clear until the keyboard's
    // focus colours it, so the knob does not shift when the ring appears.
    const KNOB: f32 = 16.0;
    const RUN: f32 = 14.0;
    let id: ElementId = id.into();
    let side = |on: bool| if on { RUN } else { 0.0 };
    let knob = || {
        div()
            .absolute()
            .top_0()
            .size(px(KNOB))
            .rounded_full()
            .bg(gpui::white())
            .shadow_sm()
    };
    let knob = match motion::travel(&id, on as u64) {
        Some(travel) => {
            let (from, to) = (side(travel.from != 0), side(on));
            let (animation_id, animation) = motion::animation(&id, travel);
            knob()
                .with_animation(animation_id, animation, move |knob, t| {
                    knob.left(px(motion::between(from, to, t)))
                })
                .into_any_element()
        }
        None => knob().left(px(side(on))).into_any_element(),
    };
    pressable(id, theme)
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(if on {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .relative()
        .flex_none()
        .w(px(34.0))
        .h(px(20.0))
        .border_2()
        .border_color(gpui::transparent_black())
        .rounded_full()
        .bg(if on { theme.active } else { theme.line_strong })
        .child(div().relative().size_full().child(knob))
        .on_click(on_click)
}

/// A card holding a group of rows. Its fill alone tells it from the
/// ground: a ring around every card made boxes inside boxes.
pub fn card(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(size::R_LG))
        .bg(theme.material)
        .overflow_hidden()
}

/// A page's title, a heading for screen readers.
pub fn page_title(id: impl Into<ElementId>, text: SharedString, theme: &Theme) -> AnyElement {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(text.clone())
        .text_size(px(size::T_XL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(text)
        .into_any_element()
}

/// A floating explanation, for `.tooltip(tip(text))`.
pub fn tip(text: SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        div()
            .max_w(px(280.0))
            .px(px(size::S3))
            .py(px(size::S2))
            .rounded(px(size::R_MD))
            .bg(t.surface)
            .border_1()
            .border_color(t.line)
            .shadow_lg()
            .text_size(px(size::T_SM))
            .text_color(t.text_2)
            .child(self.0.clone())
    }
}

/// One line of a preferences group: the label on the left, an info mark with its tip if it needs one, the control
/// on the right.
pub fn row(
    index: usize,
    label: SharedString,
    tip_text: Option<SharedString>,
    control: impl IntoElement,
    theme: &Theme,
) -> Div {
    div()
        .min_h(px(44.0))
        .px(px(size::S4))
        .py(px(size::S2))
        .flex()
        .items_center()
        .gap(px(size::S5))
        .when(index > 0, |d| d.border_t_1().border_color(theme.separator))
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .gap(px(size::S2))
                .text_size(px(size::T_MD))
                .text_color(theme.text)
                .child(label.clone())
                .when_some(tip_text, |d, text| {
                    d.child(
                        pressable(
                            ElementId::Name(SharedString::from(format!("tip-{label}"))),
                            theme,
                        )
                        .role(Role::Button)
                        .aria_label(text.clone())
                        .tooltip(tip(text))
                        .rounded_full()
                        .child(icon("info", 14.0, false, theme.text_3)),
                    )
                }),
        )
        .child(div().flex().justify_end().child(control))
}

/// A section's heading over its card, the same on every page: semibold, in
/// the text's own colour, so it holds over the room's light as well as on
/// the plain ground. With the page's title it is the only heavy text.
pub fn section(title: SharedString, theme: &Theme) -> Div {
    div()
        .text_size(px(size::T_LG))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(title)
}
