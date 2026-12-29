//! The room's curtains and shutters, under its lights: each a card that
//! draws how far it is open, says it in words, and opens, stops and closes
//! it, with a slider where the motor takes a position.

use super::LightingPage;
use super::controls::{Kind, btn, group_title};
use super::lights::columns;
use crate::covers::doing_text;
use crate::i18n::{fill, pct, t};
use crate::theme::{Theme, size};
use crate::ui;
use crate::views::bulbs::controls::{Look, icon_btn};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, Role, SharedString, Window, div,
    prelude::*, px, relative,
};
use lueur_core::cover::CoverCommand;

/// The narrowest a cover's card gets before the row takes one fewer.
const CARD_MIN: f32 = 300.0;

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
pub(crate) fn cover_buttons(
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

impl LightingPage {
    /// The section of the covers, or nothing in a room without any.
    pub(super) fn covers(
        &mut self,
        width: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let covers = self.lueur.read(cx).config.covers.clone();
        if covers.is_empty() {
            return None;
        }
        let lang = self.lueur.read(cx).lang();
        let mut cards: Vec<AnyElement> = Vec::new();
        for (i, cover) in covers.iter().enumerate() {
            let l = self.lueur.read(cx);
            let opening = l.covers.opening(&cover.id);
            let doing: SharedString = doing_text(lang, l.covers.doing(&cover.id));
            let name: SharedString = cover.name.clone().into();
            // No slider while nobody knows where it stands: it would claim a
            // place. The buttons are enough to find out.
            let slider = opening.filter(|_| cover.positionable).map(|opening| {
                let (lueur, id) = (self.lueur.clone(), cover.id.clone());
                let what = t(cx, "cover_opening");
                let label = fill(&t(cx, "labelled"), &[("name", &name), ("what", &what)]);
                ui::slider(
                    gpui::ElementId::Name(format!("cover-slider-{}", cover.id).into()),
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
            cards.push(
                div()
                    .id(("cover", i))
                    .role(Role::Group)
                    .aria_label(name.clone())
                    .aria_description(doing.clone())
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(size::S2))
                    .min_w_0()
                    .min_h(px(60.0))
                    .py(px(size::S2))
                    .px(px(size::S3))
                    .rounded(px(size::R_LG))
                    .bg(theme.material)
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
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(size::T_MD))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.text)
                                            .child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(size::T_SM))
                                            .text_color(theme.text_2)
                                            .child(doing),
                                    ),
                            )
                            .child(cover_buttons(&self.lueur, &cover.id, &name, theme, cx)),
                    )
                    .children(slider)
                    .into_any_element(),
            );
        }
        let all = (covers.len() > 1).then(|| {
            let one = |id: &'static str, key: &str, command: CoverCommand| {
                let label = t(cx, key);
                let lueur = self.lueur.clone();
                btn(id, Kind::Default, true, false, theme)
                    .aria_label(label.clone())
                    .child(label)
                    .on_click(move |_, _, cx| {
                        lueur.update(cx, |l, cx| l.move_all_covers(command, cx))
                    })
            };
            div()
                .flex()
                .gap(px(size::S2))
                .child(one("covers-open", "covers_open_all", CoverCommand::Open))
                .child(one("covers-close", "covers_close_all", CoverCommand::Close))
        });
        let title = t(cx, "covers");
        let cols = columns(width, CARD_MIN, size::S2).min(u16::MAX as usize) as u16;
        Some(
            div()
                .id("covers")
                .role(Role::Group)
                .aria_label(title.clone())
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(size::S3))
                        .min_h(px(28.0))
                        .pb(px(super::HEADING_BELOW))
                        .child(group_title(title, theme))
                        .children(all),
                )
                .child(
                    div()
                        .grid()
                        .grid_cols(cols)
                        .gap(px(size::S2))
                        .children(cards),
                )
                .into_any_element(),
        )
    }
}
