//! The Share page: sending this computer's bulbs to another one running Lueur
//! on the network, receiving theirs, and the configuration file.
//!
//! The page is split down the middle, Receive on the left and Send on the
//! right, so both halves of the journey show at once without scrolling. The
//! one who receives makes the computer visible for a while; the one who sends
//! sees it listed by name and offers it the bulbs; the offer then fills the
//! receiver's left half, to accept or refuse. What the shell knows of
//! all this is kept in [`Lueur::share`], read again whenever it changes; the
//! page keeps only what is under way here (an offer going out, an answer).

mod actions;
pub mod merge;

use crate::i18n::{self, Lang, fill, t, tn};
use crate::state::{Lueur, View, model, offer_title};
use crate::theme::{Theme, size, theme};
use crate::ui;
use crate::views::bulbs::brands::{brand, family_name};
use crate::views::bulbs::controls::{Look, btn, spinner};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, ElementId, Entity, FontWeight,
    IntoElement, Render, Role, SharedString, Stateful, Task, Window, div, ease_in_out, prelude::*,
    px,
};
use lueur_core::config::AppConfig;
use lueur_shell::share::{self, Offer, Sent, ShareStatus, SharedBulb, VISIBLE_FOR, Visible};
use merge::merge;
use std::rc::Rc;
use std::time::Duration;

/// How often the page looks at the time this computer stays visible.
const TICK: Duration = Duration::from_secs(1);

pub struct SharePage {
    lueur: Entity<Lueur>,
    /// The computers an offer is going out to, until the shell has sent it.
    sending: Vec<String>,
    /// The offers being answered, until the shell has the answer.
    answering: Vec<String>,
    /// The minutes left last drawn, so the page draws again only when the
    /// number it shows changes.
    minutes_shown: Option<u64>,
    _ticker: Task<()>,
}

impl SharePage {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let lueur = super::watch(cx);
        lueur.update(cx, |l, cx| l.refresh_share(cx));
        // The time left counts down by itself; once it runs out the shell
        // is asked again, as it has hidden this computer by then.
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let alive = this.update(cx, |this, cx| this.tick(cx));
                if alive.is_err() {
                    break;
                }
            }
        });
        SharePage {
            lueur,
            sending: Vec::new(),
            answering: Vec::new(),
            minutes_shown: None,
            _ticker: ticker,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let left = {
            let l = self.lueur.read(cx);
            if l.view != View::Share {
                return;
            }
            l.visible_left()
        };
        match left {
            Some(left) if left.is_zero() => self.lueur.update(cx, |l, cx| l.refresh_share(cx)),
            Some(left) if Some(minutes(left)) != self.minutes_shown => cx.notify(),
            _ => {}
        }
    }

    /// Make this computer visible, or hidden. Shown at once; the shell's
    /// word comes after.
    fn set_visible(&mut self, on: bool, cx: &mut Context<Self>) {
        self.lueur.update(cx, |l, cx| {
            l.share.visible_left = on.then_some(VISIBLE_FOR);
            l.share_at = std::time::Instant::now();
            cx.notify();
            l.run_then(
                cx,
                move |s| share::set_visible(s, on),
                |l, result, cx| {
                    // Done, the shell says so itself (`ShareChanged`); failed,
                    // the switch goes back to what the shell knows.
                    if let Err(e) = result {
                        l.fail(&e, cx);
                        l.refresh_share(cx);
                    }
                },
            );
        });
    }

    fn send(&mut self, to: String, cx: &mut Context<Self>) {
        if self.sending.contains(&to) {
            return;
        }
        self.sending.push(to.clone());
        cx.notify();
        let page = cx.entity().downgrade();
        self.lueur.update(cx, |l, cx| {
            let id = to.clone();
            l.run_then(
                cx,
                move |s| share::send(s, &id),
                move |l, result, cx| {
                    let _ = page.update(cx, |p, cx| {
                        p.sending.retain(|x| *x != to);
                        cx.notify();
                    });
                    if let Err(e) = result {
                        l.fail(&e, cx);
                    }
                },
            );
        });
    }

    fn answer(&mut self, offer: String, accept: bool, cx: &mut Context<Self>) {
        if self.answering.contains(&offer) {
            return;
        }
        self.answering.push(offer.clone());
        cx.notify();
        let page = cx.entity().downgrade();
        self.lueur.update(cx, |l, cx| {
            let id = offer.clone();
            l.run_then(
                cx,
                move |s| share::answer(s, &id, accept),
                move |l, result, cx| {
                    let _ = page.update(cx, |p, cx| {
                        p.answering.retain(|x| *x != offer);
                        cx.notify();
                    });
                    match result {
                        Ok(bulbs) if accept => take_bulbs(l, &bulbs, cx),
                        Ok(_) => {}
                        Err(e) => l.fail(&e, cx),
                    }
                },
            );
        });
    }

    /// An offer waiting for an answer: who sends what, and the two answers.
    /// What accepting changes is in the tip of its info mark; only what the
    /// user must do afterwards (pairing) is written out.
    fn offer(
        &self,
        offer: &Offer,
        s: &Snapshot,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let title: SharedString = offer_title(s.lang, &offer.host, offer.bulbs.len()).into();
        let known = |b: &SharedBulb| s.known.contains(&b.device_id);
        let in_room = t(cx, "share_in_room");
        let rows = offer.bulbs.iter().enumerate().map(|(i, b)| {
            let label = brand(b.kind.family(), &b.model);
            let named = !b.name.trim().is_empty();
            div()
                .flex()
                .items_center()
                .gap(px(size::S2))
                .px(px(size::S3))
                .py(px(6.0))
                .when(i > 0, |d| d.border_t_1().border_color(theme.separator))
                .child(ui::icon("bulb", 14.0, false, theme.text_3))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(size::T_MD))
                        .text_color(theme.text)
                        .child(if named { b.name.clone() } else { label.clone() })
                        .when(named && !label.is_empty(), |d| {
                            d.child(
                                div()
                                    .ml(px(size::S2))
                                    .text_size(px(size::T_SM))
                                    .text_color(theme.text_3)
                                    .child(label),
                            )
                            .flex()
                            .items_baseline()
                        }),
                )
                .when(known(b), |d| {
                    d.child(
                        div()
                            .flex_none()
                            .px(px(size::S2))
                            .rounded_full()
                            .bg(theme.surface_hover)
                            .text_size(px(size::T_XS))
                            .text_color(theme.text_2)
                            .child(in_room.clone()),
                    )
                })
        });

        // What accepting does, said only for what the offer holds.
        let mut what: Vec<SharedString> = Vec::new();
        if offer.bulbs.iter().any(known) {
            what.push(t(cx, "share_offer_known"));
        }
        if offer.bulbs.iter().any(|b| !known(b)) {
            what.push(t(cx, "share_offer_new"));
        }
        let what: SharedString = what.join(" ").into();

        // Keys never travel (nor a Hue bridge's pinned certificate): a new
        // bulb that needs one says where it gets it here.
        let new_families: Vec<&str> = offer
            .bulbs
            .iter()
            .filter(|b| !known(b))
            .map(|b| b.kind.family())
            .collect();
        let mut needing: Vec<&str> = ["hue", "nanoleaf", "tuya"]
            .into_iter()
            .filter(|f| new_families.contains(f))
            .map(family_name)
            .collect();
        let keys = needing.pop().map(|last| {
            let brands = if needing.is_empty() {
                last.to_string()
            } else {
                format!("{}{}{last}", needing.join(", "), t(cx, "share_and"))
            };
            fill(&t(cx, "share_keys"), &[("brands", &brands)])
        });

        let busy = self.answering.contains(&offer.id);
        let page = cx.entity();
        let (refuse_id, accept_id) = (offer.id.clone(), offer.id.clone());
        let refuse_page = page.clone();
        let key = |what: &str| ElementId::Name(SharedString::from(format!("{what}-{}", offer.id)));
        let buttons = div()
            .flex()
            .justify_end()
            .gap(px(size::S2))
            .child(btn(
                key("offer-refuse"),
                t(cx, "share_refuse"),
                Look::Default,
                false,
                busy,
                None,
                theme,
                move |_, _, cx| {
                    let id = refuse_id.clone();
                    refuse_page.update(cx, |p, cx| p.answer(id, false, cx));
                },
            ))
            .child(btn(
                key("offer-accept"),
                t(cx, "share_accept"),
                Look::Primary,
                false,
                busy,
                None,
                theme,
                move |_, _, cx| {
                    let id = accept_id.clone();
                    page.update(cx, |p, cx| p.answer(id, true, cx));
                },
            ));

        // An offer waits on the user: its edge and its glyph are amber, and
        // its heading says what it is. The edge carries that state, so it
        // stays; the offer has no fill of its own over its half's card.
        div()
            .id(key("offer"))
            .role(Role::Group)
            .aria_label(title.clone())
            .flex()
            .flex_col()
            .gap(px(size::S3))
            .p(px(size::S4))
            .rounded(px(size::R_MD))
            .border_1()
            .border_color(theme.active)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::S3))
                    .child(tile("bulb", true, theme))
                    .child(
                        div()
                            .id(key("offer-title"))
                            .role(Role::Heading)
                            .aria_level(3)
                            .aria_label(title.clone())
                            .flex_1()
                            .min_w_0()
                            .text_size(px(size::T_LG))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text)
                            .child(title),
                    )
                    .child(
                        ui::pressable(key("offer-what"), theme)
                            .role(Role::Button)
                            .aria_label(what.clone())
                            .tooltip(ui::tip(what))
                            .rounded_full()
                            .child(ui::icon("info", 16.0, false, theme.text_3)),
                    ),
            )
            // The bulbs offered, in a well told by its fill alone.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(size::R_SM))
                    .bg(theme.sunken)
                    .children(rows),
            )
            .children(keys.map(|k| {
                div()
                    .text_size(px(size::T_SM))
                    .text_color(theme.text_2)
                    .child(k)
            }))
            .child(buttons)
    }

    /// The left half: the switch that makes this computer visible in its
    /// head, then the offers waiting here, or what being visible means.
    fn receive(&mut self, s: &Snapshot, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let left = s.left.filter(|left| !left.is_zero());
        let on = left.is_some();
        self.minutes_shown = left.map(minutes);
        let host = s.share.host.as_str();
        let page = cx.entity();
        let switch = div()
            .flex()
            .items_center()
            .gap(px(size::S2))
            .text_size(px(size::T_SM))
            .text_color(theme.text_2)
            .child(t(cx, "share_visible_short"))
            .child(ui::switch(
                "share-visible",
                t(cx, "share_visible"),
                on,
                theme,
                move |_, _, cx| page.update(cx, |p, cx| p.set_visible(!on, cx)),
            ));
        let body: AnyElement = if !s.share.offers.is_empty() {
            let offers: Vec<AnyElement> = s
                .share
                .offers
                .iter()
                .map(|o| self.offer(o, s, theme, cx).into_any_element())
                .collect();
            div()
                .flex()
                .flex_col()
                .gap(px(size::S4))
                .children(offers)
                .into_any_element()
        } else if let Some(left) = left {
            let time = tn(cx, "share_minutes_left", minutes(left) as usize);
            let reduce = cx.reduce_motion();
            still_state(
                tile("computer", true, theme),
                fill(&t(cx, "share_visible_on"), &[("host", host)]).into(),
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(size::S2))
                    .child(
                        div()
                            .id("share-time-left")
                            .role(Role::Status)
                            .aria_label(SharedString::from(time.clone()))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(ui::icon("clock", 14.0, false, theme.text_2))
                            .child(time),
                    )
                    .child(breathing(theme, reduce, t(cx, "share_waiting_offer"))),
                theme,
            )
            .into_any_element()
        } else {
            let total = (VISIBLE_FOR.as_secs() / 60).to_string();
            still_state(
                tile("computer", false, theme),
                t(cx, "share_hidden_title"),
                div().child(fill(
                    &t(cx, "share_visible_off"),
                    &[("host", host), ("minutes", &total)],
                )),
                theme,
            )
            .into_any_element()
        };
        panel(
            "h-receive",
            t(cx, "share_receive"),
            Some(switch.into_any_element()),
            s.share.offers.is_empty(),
            body,
            theme,
        )
    }

    /// The right half: the other computers visible now, each with its
    /// button, or how to make one appear.
    fn send_half(&self, s: &Snapshot, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let count = s.bulbs.unwrap_or(0);
        let reduce = cx.reduce_motion();
        let body: AnyElement = if s.share.visible.is_empty() {
            still_state(
                tile("computer", false, theme),
                t(cx, "share_empty_title"),
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(size::S3))
                    .child(t(cx, "share_empty_how"))
                    .child(breathing(theme, reduce, t(cx, "share_looking"))),
                theme,
            )
            .into_any_element()
        } else {
            let rows: Vec<AnyElement> = s
                .share
                .visible
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    self.computer_row(i, v, s, count, theme, cx)
                        .into_any_element()
                })
                .collect();
            div().flex().flex_col().children(rows).into_any_element()
        };
        let none_to_send = (s.bulbs == Some(0)).then(|| {
            let lueur = self.lueur.clone();
            div()
                .flex()
                .items_center()
                .gap(px(size::S2))
                .mt(px(size::S4))
                .child(ui::icon("info", 14.0, false, theme.text_3))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(size::T_SM))
                        .text_color(theme.text_2)
                        .child(t(cx, "share_no_bulbs")),
                )
                .child(btn(
                    "share-open-bulbs",
                    t(cx, "share_open_bulbs"),
                    Look::Plain,
                    true,
                    false,
                    None,
                    theme,
                    move |_, _, cx| lueur.update(cx, |l, cx| l.show(View::Bulbs, cx)),
                ))
        });
        let looking = (!s.share.visible.is_empty())
            .then(|| breathing(theme, reduce, t(cx, "share_looking")).into_any_element());
        panel(
            "h-send",
            t(cx, "share_send"),
            looking,
            s.share.visible.is_empty(),
            div()
                .flex()
                .flex_col()
                .child(body)
                .children(none_to_send)
                .into_any_element(),
            theme,
        )
    }

    /// One computer that can receive: its name and where the last offer to
    /// it stands, and the button that sends.
    fn computer_row(
        &self,
        index: usize,
        v: &Visible,
        s: &Snapshot,
        count: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let sent = s
            .share
            .sent
            .iter()
            .find(|(id, _)| *id == v.id)
            .map(|(_, s)| *s);
        let sending = self.sending.contains(&v.id);
        // Told by a glyph and words, never by the colour alone.
        let status = match (sending, sent) {
            (true, _) => Some((None, t(cx, "share_sending"), theme.text_2)),
            (false, None) => None,
            (false, Some(Sent::Waiting)) => {
                Some((Some("clock"), t(cx, "share_sent_waiting"), theme.text_2))
            }
            (false, Some(Sent::Accepted)) => {
                Some((Some("check"), t(cx, "share_sent_accepted"), theme.ok))
            }
            (false, Some(Sent::Refused)) => {
                Some((Some("close"), t(cx, "share_sent_refused"), theme.text_2))
            }
            (false, Some(Sent::Unanswered)) => {
                Some((Some("alert"), t(cx, "share_sent_unanswered"), theme.text_2))
            }
        };
        let action: SharedString = match sent {
            _ if count == 0 => t(cx, "share_send_none"),
            None | Some(Sent::Waiting) => tn(cx, "share_send_n", count).into(),
            _ => t(cx, "share_send_again"),
        };
        let disabled = count == 0 || sending || sent == Some(Sent::Waiting);
        let aria: SharedString = fill(
            &t(cx, "share_send_to"),
            &[("action", &action), ("host", &v.host)],
        )
        .into();
        let key = |what: &str| ElementId::Name(SharedString::from(format!("{what}-{}", v.id)));
        let page = cx.entity();
        let to = v.id.clone();
        let button = btn(
            key("send"),
            action,
            Look::Default,
            false,
            disabled,
            sending.then(|| spinner(key("send-spin"), 12.0, theme.text_3, cx.reduce_motion())),
            theme,
            move |_, _, cx| {
                let to = to.clone();
                page.update(cx, |p, cx| p.send(to, cx));
            },
        )
        .aria_label(aria);
        let said: SharedString = match &status {
            Some((_, words, _)) => format!("{}: {words}", v.host).into(),
            None => SharedString::default(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(size::S3))
            .py(px(size::S3))
            .when(index > 0, |d| d.border_t_1().border_color(theme.separator))
            .child(tile("computer", false, theme))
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
                            .child(v.host.clone()),
                    )
                    .child(
                        div()
                            .id(key("sent"))
                            .role(Role::Status)
                            .aria_label(said)
                            .flex()
                            .items_center()
                            .gap(px(size::S1))
                            .text_size(px(size::T_SM))
                            .when_some(status, |d, (glyph, words, color)| {
                                d.text_color(color)
                                    .children(glyph.map(|g| ui::icon(g, 12.0, false, color)))
                                    .child(words)
                            }),
                    ),
            )
            .child(button)
    }

    /// The configuration as a file, in the page's head: two quiet buttons,
    /// what they do in their tips.
    fn file(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let (export, import) = (self.lueur.clone(), self.lueur.clone());
        div()
            .flex()
            .items_center()
            .gap(px(size::S2))
            .child(
                div()
                    .text_size(px(size::T_SM))
                    .text_color(theme.text_3)
                    .child(t(cx, "share_file")),
            )
            .child(
                btn(
                    "export",
                    t(cx, "export"),
                    Look::Default,
                    true,
                    false,
                    None,
                    theme,
                    move |_, _, cx| export.update(cx, |l, cx| l.export_config(cx)),
                )
                .tooltip(ui::tip(t(cx, "share_export_tip"))),
            )
            .child(
                btn(
                    "import",
                    t(cx, "import"),
                    Look::Default,
                    true,
                    false,
                    None,
                    theme,
                    move |_, _, cx| import.update(cx, |l, cx| l.import_config(cx)),
                )
                .tooltip(ui::tip(t(cx, "share_import_tip"))),
            )
    }
}

/// What the page draws from the app's state, copied so the page can be
/// drawn while the app's state is not borrowed.
struct Snapshot {
    share: ShareStatus,
    /// How long this computer stays visible from now, if it is.
    left: Option<Duration>,
    /// How many bulbs this computer would send, once known.
    bulbs: Option<usize>,
    /// The devices the room's lights already have.
    known: Vec<String>,
    lang: Lang,
}

impl Snapshot {
    fn of(l: &Lueur) -> Self {
        Snapshot {
            share: l.share.clone(),
            left: l.visible_left(),
            bulbs: l.share_bulbs,
            known: l
                .config
                .bindings
                .iter()
                .map(|b| b.device_id.clone())
                .collect(),
            lang: l.lang(),
        }
    }
}

/// Accepted bulbs, into the room, and what that did said once.
fn take_bulbs(l: &mut Lueur, bulbs: &[SharedBulb], cx: &mut Context<Lueur>) {
    if bulbs.is_empty() {
        return;
    }
    let lang = l.lang();
    let mut merged = merge::Merged::default();
    l.edit(cx, |c| {
        merged = merge(c, bulbs, |c: &AppConfig| {
            crate::views::bulbs::actions::fresh_name(lang, c)
        });
    });
    let text = merged_text(lang, merged.added.len(), merged.updated);
    match merged.added.first().cloned() {
        Some(first) => {
            let place = Rc::new(move |_: &mut Window, cx: &mut App| {
                let first = first.clone();
                model(cx).update(cx, |l, cx| {
                    l.selected_light = Some(first);
                    l.show(View::Room, cx);
                });
            });
            let label = l.t("share_place");
            l.inform_with(text, label, place, cx);
        }
        None => l.inform(text, cx),
    }
}

/// "3 bulbs added, 2 updated."
fn merged_text(lang: Lang, added: usize, updated: usize) -> String {
    match (added, updated) {
        (0, n) => format!("{}.", i18n::counted(lang, "share_updated_only", n)),
        (n, 0) => format!("{}.", i18n::counted(lang, "share_added", n)),
        (a, u) => format!(
            "{}, {}.",
            i18n::counted(lang, "share_added", a),
            i18n::counted(lang, "share_updated", u)
        ),
    }
}

/// Whole minutes left, rounded up: the last seconds still read "1 minute".
fn minutes(left: Duration) -> u64 {
    left.as_secs().div_ceil(60)
}

/// A glyph in a round well. Lit, it is amber: this computer can be seen and
/// waits on the others, or an offer waits on the user.
fn tile(glyph: &str, lit: bool, theme: &Theme) -> Div {
    div()
        .size(px(36.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(if lit { theme.active_soft } else { theme.sunken })
        .child(ui::icon(
            glyph,
            18.0,
            false,
            if lit { theme.active_text } else { theme.text_2 },
        ))
}

/// A half's state when it has nothing to list: its glyph, a line that says
/// where things stand, and what follows from it, centred.
fn still_state(glyph: Div, title: SharedString, more: Div, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(size::S2))
        .px(px(size::S4))
        .child(glyph.mb(px(size::S1)))
        .child(
            div()
                .text_size(px(size::T_LG))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text)
                .text_center()
                .child(title),
        )
        .child(
            more.max_w(px(340.0))
                .text_size(px(size::T_SM))
                .text_color(theme.text_2)
                .text_center(),
        )
}

/// Words with a dot that breathes, for something waiting on the network.
/// Under reduced motion the dot stands still: the words say it all.
fn breathing(theme: &Theme, reduce: bool, words: SharedString) -> Div {
    let dot = div().size(px(7.0)).rounded_full().bg(theme.text_3);
    let dot = if reduce {
        dot.into_any_element()
    } else {
        dot.with_animation(
            ElementId::Name(SharedString::from(format!("breathe-{words}"))),
            Animation::new(Duration::from_millis(1800)).repeat(),
            |d, t| d.opacity(0.25 + 0.75 * ease_in_out(1.0 - (2.0 * t - 1.0).abs())),
        )
        .into_any_element()
    };
    div()
        .flex()
        .items_center()
        .gap(px(size::S2))
        .text_size(px(size::T_SM))
        .text_color(theme.text_3)
        .child(dot)
        .child(words)
}

/// One half of the page: its heading on the page's ground, starting on its
/// card's left edge as on the other pages, what stands on the heading's
/// right, and under them the card with its content, centred when it is
/// only a state.
fn panel(
    id: &'static str,
    title: SharedString,
    right: Option<AnyElement>,
    centred: bool,
    body: AnyElement,
    theme: &Theme,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(size::S3))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(size::S3))
                .min_h(px(24.0))
                .child(
                    ui::section(title.clone(), theme)
                        .id(id)
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(title),
                )
                .children(right),
        )
        .child(
            ui::card(theme)
                .flex_1()
                .p(px(size::S5))
                .when(centred, |d| d.justify_center().py(px(size::S6)))
                .child(body),
        )
}

impl Render for SharePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *theme(cx);
        let s = Snapshot::of(self.lueur.read(cx));
        // Read out when an offer arrives while the page shows.
        let news: SharedString = s
            .share
            .offers
            .last()
            .map(|o| offer_title(s.lang, &o.host, o.bulbs.len()).into())
            .unwrap_or_default();
        let receive = self.receive(&s, &theme, cx);
        let send = self.send_half(&s, &theme, cx);
        let file = self.file(&theme, cx);
        let viewport = window.viewport_size();
        // Side by side, the halves take the height the window has under its
        // bar and the column's padding (see `window::PageColumn`); stacked,
        // in a narrow window, each takes what it needs.
        let wide = viewport.width >= px(1100.0);
        let bar = if crate::titlebar::OWN {
            crate::titlebar::HEIGHT
        } else {
            size::S3
        };
        let room = viewport.height - px(bar + size::S3 + size::S6);

        // Each half is a section like those of the other pages: a heading,
        // then its card. Side by side they share the height; stacked, the
        // second heading keeps the room a section has above it.
        let halves = div()
            .flex_1()
            .flex()
            .when(wide, |d| d.flex_row().gap(px(size::S5)))
            .when(!wide, |d| d.flex_col().gap(px(size::S6)))
            .child(receive)
            .child(send);

        let page = div()
            .flex_1()
            .w_0()
            .min_w_0()
            .max_w(px(1040.0))
            .when(wide, |d| d.min_h(room))
            .flex()
            .flex_col()
            .gap(px(size::S6))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(size::S4))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(size::S1))
                            .child(ui::page_title("page-title", t(cx, "nav_share"), &theme))
                            .child(
                                div()
                                    .text_size(px(size::T_MD))
                                    .text_color(theme.text_2)
                                    .child(t(cx, "share_intro")),
                            ),
                    )
                    .child(file)
                    .child(
                        div()
                            .id("share-status")
                            .role(Role::Status)
                            .aria_label(news)
                            .size_0()
                            .overflow_hidden(),
                    ),
            )
            .child(halves);
        div().size_full().flex().justify_center().child(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_seconds_still_count_as_a_minute() {
        assert_eq!(minutes(Duration::from_secs(600)), 10);
        assert_eq!(minutes(Duration::from_secs(599)), 10);
        assert_eq!(minutes(Duration::from_secs(1)), 1);
        assert_eq!(minutes(Duration::ZERO), 0);
    }

    #[test]
    fn what_an_accepted_offer_did_reads_as_one_sentence() {
        assert_eq!(merged_text(Lang::En, 3, 2), "3 bulbs added, 2 updated.");
        assert_eq!(
            merged_text(Lang::Fr, 3, 2),
            "3 ampoules ajoutées, 2 mises à jour."
        );
        assert_eq!(merged_text(Lang::Fr, 1, 0), "1 ampoule ajoutée.");
        assert_eq!(merged_text(Lang::En, 0, 1), "1 bulb updated.");
    }
}
