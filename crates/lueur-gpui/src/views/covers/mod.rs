//! The Curtains page: the curtains and shutters of the room, moved one by one
//! or all together, and brought back to their favourite position. They are
//! found and paired on the Devices page, named and removed on the Room page.

mod card;

use crate::i18n::t;
use crate::state::{Lueur, View};
use crate::theme::{Theme, size, theme};
use crate::ui;
use crate::views::devices::controls::{Look, btn};
pub(crate) use card::cover_mark;
use gpui::{
    AnyElement, Context, ElementId, Entity, FontWeight, IntoElement, Render, Window, div,
    prelude::*, px,
};
use lueur_core::cover::{Cover, CoverCommand};

/// The narrowest windows that show the curtains two by two, and three by
/// three.
const TWO_COLUMNS: f32 = 760.0;
const THREE_COLUMNS: f32 = 1060.0;

/// How many cards stand side by side in a window `width` wide.
fn columns(width: f32) -> u16 {
    match width {
        w if w >= THREE_COLUMNS => 3,
        w if w >= TWO_COLUMNS => 2,
        _ => 1,
    }
}

pub struct CoversPage {
    lueur: Entity<Lueur>,
}

fn key(what: &str, id: &str) -> ElementId {
    ElementId::Name(format!("{what}-{id}").into())
}

impl CoversPage {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        CoversPage {
            lueur: crate::views::watch(cx),
        }
    }

    /// Everything at once, when there is more than one to move.
    fn all(&self, own: &[Cover], theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if own.len() < 2 {
            return None;
        }
        let button = |id: &'static str, label: &str| {
            let label = t(cx, label);
            let lueur = self.lueur.clone();
            move |act: fn(&mut Lueur, &mut Context<Lueur>)| {
                btn(
                    id,
                    label,
                    Look::Default,
                    false,
                    false,
                    None,
                    theme,
                    move |_, _, cx| lueur.update(cx, act),
                )
            }
        };
        let favorites = own
            .iter()
            .filter(|c| self.lueur.read(cx).covers.favorite(c).is_some())
            .count();
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap(px(size::S2))
                .child(button("covers-open", "covers_open_all")(|l, cx| {
                    l.move_all_covers(CoverCommand::Open, cx)
                }))
                .child(button("covers-stop", "covers_stop_all")(|l, cx| {
                    l.move_all_covers(CoverCommand::Stop, cx)
                }))
                .child(button("covers-close", "covers_close_all")(|l, cx| {
                    l.move_all_covers(CoverCommand::Close, cx)
                }))
                .when(favorites > 1, |d| {
                    d.child(button("covers-favorite", "covers_favorite_all")(|l, cx| {
                        l.favorite_all_covers(cx)
                    }))
                })
                .into_any_element(),
        )
    }

    /// Before the first curtain: where they are added.
    fn empty(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let lueur = self.lueur.clone();
        ui::card(theme)
            .items_center()
            .gap(px(size::S3))
            .px(px(size::S5))
            .py(px(size::S6))
            .text_size(px(size::T_MD))
            .text_center()
            .child(
                div()
                    .text_color(theme.text)
                    .font_weight(FontWeight::MEDIUM)
                    .child(t(cx, "e_no_covers")),
            )
            .child(div().text_color(theme.text_2).child(t(cx, "covers_first")))
            .child(btn(
                "covers-find",
                t(cx, "share_open_devices"),
                Look::Primary,
                false,
                false,
                None,
                theme,
                move |_, _, cx| lueur.update(cx, |l, cx| l.show(View::Devices, cx)),
            ))
            .into_any_element()
    }

    /// To the Devices page, for a cover not linked to this computer yet: its
    /// hub is paired there, or Smart Life signed in to.
    fn link(&mut self, tuya: bool, cx: &mut Context<Self>) {
        self.lueur.update(cx, |l, cx| {
            l.tuya_asked = tuya;
            l.show(View::Devices, cx);
        });
    }
}

impl Render for CoversPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *theme(cx);
        let own = self.lueur.read(cx).config.covers.clone();
        let all = self.all(&own, &theme, cx);
        let body = if own.is_empty() {
            self.empty(&theme, cx)
        } else {
            let cards: Vec<AnyElement> = own
                .iter()
                .map(|c| self.card(c, &theme, window, cx))
                .collect();
            let columns = columns(f32::from(window.viewport_size().width));
            div()
                .grid()
                .grid_cols(columns)
                .gap(px(size::S3))
                .children(cards)
                .into_any_element()
        };
        let page = div()
            .flex_1()
            .w_0()
            .min_w_0()
            .max_w(px(1040.0))
            .flex()
            .flex_col()
            .gap(px(size::S6))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(size::S4))
                    .min_h(px(34.0))
                    .child(ui::page_title("page-title", t(cx, "nav_covers"), &theme))
                    .children(all),
            )
            .child(body);
        div().flex().justify_center().child(page)
    }
}
