//! One curtain or shutter of the room: a card that draws how far it is open,
//! says it in words, and opens, stops and closes it, with a slider where the
//! motor takes a position. A star brings it back to its favourite position,
//! and a pin makes the one it is at the favourite.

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

/// Open, stop and close, for the cover `id` called `name`.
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
        icon_btn(
            gpui::ElementId::Name(format!("cover-{glyph}-{id}").into()),
            glyph,
            label.into(),
            what,
            Look::Plain,
            theme,
            move |_, _, cx| {
                let moves = vec![(id.clone(), command)];
                lueur.update(cx, |l, cx| l.move_covers(moves, cx));
            },
        )
    });
    div().flex().flex_none().gap(px(2.0)).children(buttons)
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
        let family = cover.kind.family();
        let linked = state != Doing::Unlinked;
        let name: SharedString = cover.name.clone().into();
        // No slider while nobody knows where it stands: it would claim a
        // place. The buttons are enough to find out.
        let slider = opening
            .filter(|_| cover.positionable && linked)
            .map(|opening| {
                let (lueur, id) = (self.lueur.clone(), cover.id.clone());
                let what = t(cx, "cover_opening");
                let label = fill(&t(cx, "labelled"), &[("name", &name), ("what", &what)]);
                ui::slider(
                    key("cover-slider", &cover.id),
                    label.into(),
                    f32::from(opening),
                    (0.0, 100.0, 5.0),
                    move |v, _, cx| {
                        let to = v.round().clamp(0.0, 100.0) as u8;
                        lueur.update(cx, |l, cx| l.slide_cover(id.clone(), to, cx));
                    },
                )
                .format(move |v| pct(lang, v / 100.0))
                .render(theme, window, cx)
                .into_any_element()
            });
        // One that came from another computer, or from a file, waits for its
        // pairing here, which the Devices page takes care of.
        let controls = if linked {
            div()
                .flex()
                .flex_none()
                .gap(px(2.0))
                .child(cover_buttons(&self.lueur, &cover.id, &name, theme, cx))
                // Its place is kept, so the buttons line up from card to card.
                .child(
                    div()
                        .size(px(28.0))
                        .flex_none()
                        .children(self.favorite_button(cover, theme, cx)),
                )
                .into_any_element()
        } else {
            let tuya = family == Family::Tuya;
            btn(
                key("cover-link", &cover.id),
                t(cx, if tuya { "tuya_open" } else { "pair" }),
                Look::Default,
                true,
                false,
                None,
                theme,
                cx.listener(move |this, _, _, cx| this.link(tuya, cx)),
            )
            .into_any_element()
        };
        // The favourite is set from where the cover stands, beside the
        // slider that brought it there.
        let slider = slider.map(|slider| {
            div()
                .flex()
                .items_center()
                .gap(px(size::S2))
                .child(div().flex_1().min_w_0().child(slider))
                .child(
                    div()
                        .size(px(28.0))
                        .flex_none()
                        .children(self.keep_button(cover, theme, cx)),
                )
        });
        ui::card(theme)
            .id(key("cover", &cover.id))
            .role(Role::Group)
            .aria_label(name.clone())
            .aria_description(doing.clone())
            .justify_center()
            .gap(px(size::S2))
            .min_w_0()
            .min_h(px(64.0))
            .py(px(size::S2))
            .pl(px(size::S4))
            .pr(px(size::S3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::S3))
                    .child(cover_mark(opening, theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(size::T_MD))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text)
                                    .truncate()
                                    .child(name.clone()),
                            )
                            .child(
                                note(format!("{doing}, {}", family_name(family)), theme)
                                    .text_color(theme.text_2)
                                    .truncate(),
                            ),
                    )
                    .child(controls),
            )
            .children(slider)
            .into_any_element()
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
            icon_btn(
                key("cover-favorite", &cover.id),
                "star",
                label.into(),
                what,
                Look::Plain,
                theme,
                move |_, _, cx| lueur.update(cx, |l, cx| l.favorite_cover(&id, cx)),
            )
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
