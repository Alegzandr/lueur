//! One curtain or shutter of the room: a card that draws it as a window, its
//! shutter as far down as the real one. Where the motor takes a position the
//! shutter is pulled there; beside it, three buttons open, stop and close.
//! Under them, a star brings it back to its favourite position, and a pin
//! makes the one it is at the favourite.

use super::{CoversPage, key};
use crate::covers::{Doing, Favorite, doing_text, family_name};
use crate::i18n::{fill, pct, t};
use crate::theme::{Theme, size};
use crate::ui;
use crate::views::devices::controls::{Look, btn, icon_btn, note};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, Role, SharedString, Window, div,
    prelude::*, px, relative,
};
use lueur_core::cover::{Cover, CoverCommand, Family};

/// A window with its blind as far down as the cover is closed. In ink, never
/// in amber: a curtain gives no light of its own. Dashed while nobody knows
/// where it is.
pub(crate) fn cover_mark(opening: Option<u8>, theme: &Theme) -> Div {
    let frame = div()
        .size(px(28.0))
        .flex_none()
        .rounded(px(size::R_SM))
        .border_1()
        .border_color(theme.line_strong)
        .overflow_hidden();
    match opening {
        None => frame
            .border_dashed()
            .flex()
            .items_center()
            .justify_center()
            .child(ui::icon("blinds", 14.0, false, theme.text_2)),
        Some(open) => {
            let drop = f32::from(100 - open.min(100)) / 100.0;
            frame.child(div().w_full().h(relative(drop)).bg(theme.text_3))
        }
    }
}

/// The height of the window drawn on a card.
const SHADE: f32 = 216.0;

/// Open, stop and close, for the cover `id` called `name`: one piece as
/// high as the window beside it, open at the top and close at the bottom, where
/// they send the shutter.
fn cover_buttons(
    lueur: &gpui::Entity<crate::state::Lueur>,
    id: &str,
    name: &str,
    theme: &Theme,
    cx: &App,
) -> Div {
    let buttons = [
        ("up", "cover_do_open", CoverCommand::Open),
        ("stop", "cover_do_stop", CoverCommand::Stop),
        ("down", "cover_do_close", CoverCommand::Close),
    ]
    .map(|(glyph, what, command)| {
        let what = t(cx, what);
        let label = fill(&t(cx, "labelled"), &[("name", name), ("what", &what)]);
        let (lueur, id) = (lueur.clone(), id.to_string());
        let id_of = gpui::ElementId::Name(format!("cover-{glyph}-{id}").into());
        let wash = ui::hover_wash(ui::wash_id(&id_of), theme.surface_hover, size::R_MD);
        ui::pressable(id_of, theme)
            .role(Role::Button)
            .aria_label(label)
            .tooltip(ui::tip(what))
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(size::R_MD))
            .active(|s| s.bg(theme.surface_pressed))
            .child(wash)
            .child(ui::icon(glyph, 20.0, false, theme.text))
            .on_click(move |_, _, cx| {
                let moves = vec![(id.clone(), command)];
                lueur.update(cx, |l, cx| l.move_covers(moves, cx));
            })
    });
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(48.0))
        .h(px(SHADE))
        .p(px(3.0))
        .gap(px(2.0))
        .rounded(px(size::R_MD + 3.0))
        .border_1()
        .border_color(theme.line)
        .bg(theme.surface_2)
        .shadow(ui::lit_edge(theme))
        .children(buttons)
}

impl CoversPage {
    pub(super) fn card(
        &mut self,
        cover: &Cover,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.lueur.read(cx);
        let lang = l.lang();
        let state = l.covers.doing(&cover.id);
        let doing = doing_text(lang, state);
        let opening = l.covers.opening(&cover.id);
        let favorite = l.covers.favorite(cover).and_then(Favorite::position);
        let family = cover.kind.family();
        let linked = state != Doing::Unlinked;
        let name: SharedString = cover.name.clone().into();
        // Not pulled while nobody knows where it stands: it would claim a
        // place. The buttons are enough to find out.
        let shade = match opening {
            Some(opening) if cover.positionable && linked => {
                let (lueur, id) = (self.lueur.clone(), cover.id.clone());
                let what = t(cx, "cover_opening");
                let label = fill(&t(cx, "labelled"), &[("name", &name), ("what", &what)]);
                ui::shade_slider(
                    key("cover-slider", &cover.id),
                    label.into(),
                    pct(lang, f32::from(opening) / 100.0).into(),
                    opening,
                    favorite,
                    SHADE,
                    move |to, _, cx| {
                        lueur.update(cx, |l, cx| l.slide_cover(id.clone(), to, cx));
                    },
                    theme,
                    window,
                    cx,
                )
                .into_any_element()
            }
            // Not linked, it says so where its shutter would be.
            _ if !linked => ui::shade(&key("cover-shade", &cover.id), None, None, SHADE, theme)
                .flex_col()
                .gap(px(size::S3))
                .px(px(size::S4))
                .text_center()
                .child(note(doing.clone(), theme).text_color(theme.text_2))
                .into_any_element(),
            _ => div()
                .p(px(2.0))
                .child(ui::shade(
                    &key("cover-shade", &cover.id),
                    opening,
                    favorite.filter(|_| opening.is_some()),
                    SHADE,
                    theme,
                ))
                .into_any_element(),
        };
        // One that came from another computer, or from a file, waits for its
        // pairing here, which the Devices page takes care of.
        let foot = if linked {
            div()
                .flex()
                .items_center()
                .gap(px(size::S2))
                // Kept without a favourite, so the cards of a row line up.
                .min_h(px(28.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(size::T_MD))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(self.standing(cover, doing.clone(), cx)),
                )
                .children(self.favorite_button(cover, theme, cx))
                .children(self.keep_button(cover, theme, cx))
        } else {
            let tuya = family == Family::Tuya;
            div().flex().min_h(px(28.0)).child(btn(
                key("cover-link", &cover.id),
                t(cx, if tuya { "tuya_open" } else { "pair" }),
                Look::Default,
                false,
                false,
                None,
                theme,
                cx.listener(move |this, _, _, cx| this.link(tuya, cx)),
            ))
        };
        let head = div().flex().items_start().gap(px(size::S3)).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(size::T_LG))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .truncate()
                        .child(name.clone()),
                )
                .child(
                    note(family_name(family), theme)
                        .text_color(theme.text_2)
                        .truncate(),
                ),
        );
        ui::card(theme)
            .id(key("cover", &cover.id))
            .role(Role::Group)
            .aria_label(name)
            .aria_description(doing)
            .gap(px(size::S3))
            .min_w_0()
            .p(px(size::S4))
            .child(head)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::S3))
                    .child(div().flex_1().min_w_0().child(shade))
                    .when(linked, |d| {
                        d.child(cover_buttons(
                            &self.lueur,
                            &cover.id,
                            &cover.name,
                            theme,
                            cx,
                        ))
                    }),
            )
            .child(foot)
            .into_any_element()
    }

    /// Where the cover stands, in words, with where it is going when it was
    /// sent to a place.
    fn standing(&self, cover: &Cover, doing: SharedString, cx: &Context<Self>) -> SharedString {
        let l = self.lueur.read(cx);
        match l.covers.doing(&cover.id) {
            Doing::Moving(Some(to)) => fill(
                &t(cx, "cover_moving_to"),
                &[("n", &pct(l.lang(), f32::from(to) / 100.0))],
            )
            .into(),
            _ => doing,
        }
    }

    /// The star, for a cover that has a favourite position.
    fn favorite_button(
        &self,
        cover: &Cover,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let l = self.lueur.read(cx);
        let favorite = l.covers.favorite(cover)?;
        // Somfy's users know theirs by the name on the remote.
        let my = matches!(favorite, Favorite::Motor(_)) && cover.kind.family() == Family::Somfy;
        let mut what = t(
            cx,
            if my {
                "cover_go_my"
            } else {
                "cover_go_favorite"
            },
        );
        if let Some(p) = favorite.position() {
            what = format!("{what}, {}", pct(l.lang(), f32::from(p) / 100.0)).into();
        }
        let label = fill(
            &t(cx, "labelled"),
            &[("name", &cover.name), ("what", &what)],
        );
        let (lueur, id) = (self.lueur.clone(), cover.id.clone());
        Some(
            btn(
                key("cover-favorite", &cover.id),
                t(cx, "cover_favorite"),
                Look::Default,
                false,
                false,
                Some(ui::icon("star", 14.0, false, theme.text).into_any_element()),
                theme,
                move |_, _, cx| lueur.update(cx, |l, cx| l.favorite_cover(&id, cx)),
            )
            .aria_label(label)
            .tooltip(ui::tip(what))
            .into_any_element(),
        )
    }

    /// The pin: make where the cover stands its favourite, or, there
    /// already, forget it. Nothing while it moves, nor for a favourite its
    /// motor keeps and stands at.
    fn keep_button(&self, cover: &Cover, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let l = self.lueur.read(cx);
        let Doing::At(at) = l.covers.doing(&cover.id) else {
            return None;
        };
        let favorite = l.covers.favorite(cover);
        let there = favorite
            .and_then(Favorite::position)
            .is_some_and(|p| p.abs_diff(at) <= 1);
        let (glyph, what, to) = match favorite {
            Some(Favorite::Kept(_)) if there => ("pin-off", "cover_drop_favorite", None),
            _ if there => return None,
            _ if l.covers.keeps_its_own(&cover.id) => ("pin", "cover_keep_my", Some(at)),
            _ => ("pin", "cover_keep_favorite", Some(at)),
        };
        let what = fill(
            &t(cx, what),
            &[("n", &pct(l.lang(), f32::from(at) / 100.0))],
        );
        let label = fill(
            &t(cx, "labelled"),
            &[("name", &cover.name), ("what", &what)],
        );
        let (lueur, id) = (self.lueur.clone(), cover.id.clone());
        Some(
            icon_btn(
                key("cover-keep", &cover.id),
                glyph,
                label.into(),
                what.into(),
                Look::Plain,
                theme,
                move |_, _, cx| lueur.update(cx, |l, cx| l.keep_favorite(&id, to, cx)),
            )
            .into_any_element(),
        )
    }
}
