//! The curtains and shutters on the Bulbs page: those of the room, which can
//! be tried, renamed and removed here, those the network offers, and the
//! hubs waiting to be paired, each with what its brand asks for.
//!
//! An entity of its own, so its search and its pairing leave the bulbs'
//! alone. It searches when the page does.

use super::actions::MAX_LIGHT_NAME;
use super::controls::{Look, btn, disclosure, group_head, icon_btn, note, spinner};
use crate::covers::{doing_text, family_name, name_or_number};
use crate::i18n::{error_text, fill, t};
use crate::state::{Lueur, model};
use crate::theme::{Theme, size, theme};
use crate::ui::{self, InputEvent, TextInput};
use crate::views::lighting::{cover_buttons, cover_mark};
use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, Focusable, FontWeight, IntoElement,
    Render, Role, SharedString, Subscription, Task, Window, div, prelude::*, px,
};
use lueur_core::cover::{Cover, CoverHub, Family, Pairing};
use lueur_shell::error::AppError;
use lueur_shell::service;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long a search listens.
const SEARCH_MS: u64 = 3000;
/// How long a hub waits for its button to be pressed.
const BUTTON_WINDOW: Duration = Duration::from_secs(30);
/// How long a hub is given to be unplugged, plugged back in and started.
const POWER_WINDOW: Duration = Duration::from_secs(240);
/// The longest token or key a field takes.
const MAX_SECRET: usize = 128;

/// The hub being paired: one at a time.
struct Joining {
    hub: CoverHub,
    step: Step,
    /// The field for its token or key, when its family asks for one.
    secret: Option<Entity<TextInput>>,
    _sub: Option<Subscription>,
}

enum Step {
    /// The field waits to be filled.
    Typing,
    /// Asking the hub, until then when it waits for a gesture.
    Waiting(Option<Instant>),
    Failed(AppError),
}

/// A cover whose name is being typed.
struct Renaming {
    id: String,
    /// Its name as the field was entered, to give back if it is left empty.
    before: String,
    input: Entity<TextInput>,
    _subs: Vec<Subscription>,
}

pub struct CoversPanel {
    lueur: Entity<Lueur>,
    /// What the last search found, those of the room included.
    found: Vec<Cover>,
    waiting: Vec<CoverHub>,
    searching: bool,
    searched: bool,
    joining: Option<Joining>,
    /// Bumped by every pairing started or cancelled, so an older one still
    /// waiting on its hub knows to stop.
    run: u64,
    renaming: Option<Renaming>,
    help_open: bool,
    /// Places the keyboard is sent to, by name.
    handles: HashMap<String, FocusHandle>,
    focus_next: Option<String>,
    /// Redraws the countdown.
    _ticker: Option<Task<()>>,
    _sub: Subscription,
}

fn key(what: &str, id: &str) -> ElementId {
    ElementId::Name(format!("{what}-{id}").into())
}

impl CoversPanel {
    pub fn new(lueur: Entity<Lueur>, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&lueur, |_, _, cx| cx.notify());
        CoversPanel {
            lueur,
            found: Vec::new(),
            waiting: Vec::new(),
            searching: false,
            searched: false,
            joining: None,
            run: 0,
            renaming: None,
            help_open: false,
            handles: HashMap::new(),
            focus_next: None,
            _ticker: None,
            _sub: sub,
        }
    }

    fn handle(&mut self, key: &str, tab_stop: bool, cx: &mut Context<Self>) -> FocusHandle {
        self.handles
            .entry(key.to_string())
            .or_insert_with(|| cx.focus_handle().tab_stop(tab_stop))
            .clone()
    }

    /// Look for covers and hubs. `quiet` keeps a failure of the search at
    /// launch from showing.
    pub fn search(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if self.searching {
            return;
        }
        self.searching = true;
        cx.notify();
        let shell = self.lueur.read(cx).shell.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { service::discover_covers(&shell, Some(SEARCH_MS)) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.searching = false;
                this.searched = true;
                match result {
                    Ok(found) => {
                        this.found = found.covers;
                        this.waiting = found.waiting;
                        this.lueur.update(cx, |l, cx| {
                            l.note_covers(found.states, cx);
                            // Those of the room may answer elsewhere now.
                            l.reload_config(cx);
                        });
                    }
                    Err(e) if !quiet => this.lueur.update(cx, |l, cx| l.fail(&e, cx)),
                    Err(e) => log::warn!("cannot search for covers: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Start pairing `hub`: its field, or the wait for a gesture.
    fn join(&mut self, hub: CoverHub, window: &mut Window, cx: &mut Context<Self>) {
        self.run += 1;
        if hub.family.pairing() == Pairing::Secret {
            let what = secret_key(hub.family);
            let input = cx.new(|cx| TextInput::new(cx, "", t(cx, what), "", MAX_SECRET));
            let sub = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Submit) {
                    this.ask(cx);
                }
            });
            input.read(cx).focus_handle(cx).focus(window, cx);
            self.joining = Some(Joining {
                hub,
                step: Step::Typing,
                secret: Some(input),
                _sub: Some(sub),
            });
            cx.notify();
        } else {
            self.joining = Some(Joining {
                hub,
                step: Step::Typing,
                secret: None,
                _sub: None,
            });
            self.focus_next = Some("cancel".into());
            self.ask(cx);
        }
    }

    /// Ask the hub for its grant, again and again while it waits for a
    /// gesture.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let Some(j) = &mut self.joining else { return };
        if matches!(j.step, Step::Waiting(_)) {
            return;
        }
        let secret = j
            .secret
            .as_ref()
            .map(|i| i.read(cx).text().trim().to_string())
            .unwrap_or_default();
        if j.secret.is_some() && secret.is_empty() {
            return;
        }
        let window = match j.hub.family.pairing() {
            Pairing::Button => Some(BUTTON_WINDOW),
            Pairing::PowerCycle => Some(POWER_WINDOW),
            _ => None,
        };
        let until = window.map(|w| Instant::now() + w);
        j.step = Step::Waiting(until);
        let hub = j.hub.clone();
        self.run += 1;
        let run = self.run;
        if until.is_some() {
            self.count_down(cx);
        }
        cx.notify();
        let shell = self.lueur.read(cx).shell.clone();
        cx.spawn(async move |this, cx| {
            let result = loop {
                let (s, h, k) = (shell.clone(), hub.clone(), secret.clone());
                let r = cx
                    .background_executor()
                    .spawn(async move { service::pair_cover_hub(&s, &h, &k) })
                    .await;
                let Err(e) = r else { break Ok(()) };
                let current = this.read_with(cx, |p, _| p.run == run).unwrap_or(false);
                let in_time = until.is_some_and(|u| Instant::now() < u);
                // A hub plugged back in does not answer until it has
                // started: that is part of the wait, not a failure.
                let expected = e.code == "pair_waiting"
                    || (e.code == "pair_failed" && hub.family.pairing() == Pairing::PowerCycle);
                if !expected || !in_time || !current {
                    break Err(e);
                }
                cx.background_executor()
                    .timer(Duration::from_millis(1500))
                    .await;
            };
            let _ = this.update(cx, |p, cx| {
                let paired = result.is_ok();
                // Even when cancelled meanwhile: the shell keeps the
                // pairing, so the config here must catch up with it.
                if paired {
                    p.lueur.update(cx, |l, cx| l.reload_config(cx));
                }
                if p.run != run {
                    return;
                }
                match result {
                    Ok(()) => {
                        p.joining = None;
                        p.focus_next = Some("head".into());
                        // Its covers now show up.
                        p.waiting.retain(|h| h.id != hub.id);
                        p.search(false, cx);
                    }
                    Err(e) => {
                        if let Some(j) = &mut p.joining {
                            j.step = Step::Failed(e);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Give up the pairing, the keyboard back on the hub's Pair button.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.run += 1;
        if let Some(j) = self.joining.take() {
            self.focus_next = Some(format!("pair-{}", j.hub.id));
        }
        cx.notify();
    }

    /// Redraw the countdown while a hub waits for a gesture.
    fn count_down(&mut self, cx: &mut Context<Self>) {
        self._ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let waiting = this.update(cx, |p, cx| {
                    cx.notify();
                    p.joining
                        .as_ref()
                        .is_some_and(|j| matches!(j.step, Step::Waiting(_)))
                });
                if !waiting.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    /// Turn a cover's name into a field, the keyboard in it.
    fn start_rename(
        &mut self,
        id: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_rename(cx);
        let label = t(cx, "cover_name");
        let input = cx.new(|cx| TextInput::new(cx, name.clone(), label, "", MAX_LIGHT_NAME));
        let focus = input.read(cx).focus_handle(cx);
        let cover = id.clone();
        let typed = cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
            match event {
                InputEvent::Changed => {
                    let text = input.read(cx).text().to_string();
                    this.rename(&cover, text, cx);
                }
                // Enter leaves the field, the keyboard back on the name.
                InputEvent::Submit => {
                    this.focus_next = Some(format!("name-{cover}"));
                    this.finish_rename(cx);
                }
            }
        });
        let left = cx.on_blur(&focus, window, |this, _, cx| this.finish_rename(cx));
        focus.focus(window, cx);
        self.renaming = Some(Renaming {
            id,
            before: name,
            input,
            _subs: vec![typed, left],
        });
        cx.notify();
    }

    fn rename(&self, id: &str, name: String, cx: &mut Context<Self>) {
        self.lueur.update(cx, |l, cx| {
            l.edit(cx, |c| {
                if let Some(cover) = c.covers.iter_mut().find(|x| x.id == id) {
                    cover.name = name;
                }
            })
        });
    }

    /// Leave the field: a cover left without a name gets its old one back.
    fn finish_rename(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.renaming.take() else {
            return;
        };
        let typed = r.input.read(cx).text().trim().to_string();
        let name = if typed.is_empty() { r.before } else { typed };
        self.rename(&r.id, name, cx);
        cx.notify();
    }

    /// Take a cover out of the room, with an undo in the toast.
    fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.focus_next = Some("head".into());
        let id = id.to_string();
        self.lueur.update(cx, |l, cx| {
            let Some(index) = l.config.covers.iter().position(|c| c.id == id) else {
                return;
            };
            let cover = l.config.covers[index].clone();
            l.edit(cx, |c| {
                c.covers.remove(index);
            });
            let text = fill(&l.t("cover_removed"), &[("name", &cover.name)]);
            let undo = Rc::new(move |_: &mut Window, cx: &mut App| {
                let cover = cover.clone();
                model(cx).update(cx, |l, cx| {
                    l.edit(cx, |c| {
                        if !c.covers.iter().any(|x| x.id == cover.id) {
                            c.covers.insert(index.min(c.covers.len()), cover);
                        }
                    })
                });
            });
            let label = l.t("undo");
            l.inform_with(text, label, undo, cx);
        });
        cx.notify();
    }

    /// One line of the list: a mark, words, and what can be done.
    fn row(&self, first: bool, theme: &Theme) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(px(size::S3))
            .min_h(px(56.0))
            .py(px(size::S2))
            .pr(px(size::S3))
            .pl(px(size::S4))
            .when(!first, |r| r.border_t_1().border_color(theme.separator))
    }

    fn words(name: impl IntoElement, meta: SharedString, theme: &Theme) -> gpui::Div {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(name)
            .child(note(meta, theme).truncate())
    }

    fn plain_name(name: SharedString, theme: &Theme) -> gpui::Div {
        div()
            .text_size(px(size::T_MD))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.text)
            .truncate()
            .child(name)
    }

    /// A cover of the room.
    fn own_row(
        &mut self,
        first: bool,
        cover: &Cover,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let l = self.lueur.read(cx);
        let doing = doing_text(l.lang(), l.covers.doing(&cover.id));
        let opening = l.covers.opening(&cover.id);
        let meta = format!("{doing}, {}", family_name(cover.kind.family()));
        let editing = self
            .renaming
            .as_ref()
            .filter(|r| r.id == cover.id)
            .map(|r| r.input.clone());
        let focus = self.handle(&format!("name-{}", cover.id), true, cx);
        let name: AnyElement = match editing {
            Some(input) => div().ml(px(-9.0)).child(input).into_any_element(),
            // Plain text until it is pointed at or chosen, then a field, as
            // a light's name.
            None => {
                let (id, current) = (cover.id.clone(), cover.name.clone());
                ui::pressable(key("cover-name", &cover.id), theme)
                    .track_focus(&focus)
                    .role(Role::TextInput)
                    .aria_label(t(cx, "cover_name"))
                    .aria_value(SharedString::from(cover.name.clone()))
                    .cursor_text()
                    .ml(px(-9.0))
                    .h(px(28.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .rounded(px(size::R_MD))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .hover(|s| s.bg(theme.surface).border_color(theme.line_strong))
                    .child(Self::plain_name(cover.name.clone().into(), theme))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_rename(id.clone(), current.clone(), window, cx)
                    }))
                    .into_any_element()
            }
        };
        let what = t(cx, "remove_cover");
        let label = fill(
            &t(cx, "labelled"),
            &[("name", &cover.name), ("what", &what)],
        );
        let id = cover.id.clone();
        self.row(first, theme)
            .child(cover_mark(opening, theme))
            .child(Self::words(name, meta.into(), theme))
            .child(cover_buttons(
                &self.lueur,
                &cover.id,
                &cover.name,
                theme,
                cx,
            ))
            .child(icon_btn(
                key("cover-remove", &cover.id),
                "trash",
                label.into(),
                what,
                Look::Danger,
                theme,
                cx.listener(move |this, _, _, cx| this.remove(&id, cx)),
            ))
            .into_any_element()
    }

    /// A cover the network offers.
    fn found_row(
        &self,
        first: bool,
        cover: &Cover,
        name: String,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut meta = family_name(cover.kind.family()).to_string();
        // TaHoma's is the English name of a class, not of a product.
        if !cover.model.is_empty() && cover.kind.family() != Family::Somfy {
            meta = format!("{meta}, {}", cover.model);
        }
        let add = t(cx, "add");
        let label = fill(&t(cx, "labelled"), &[("name", &name), ("what", &add)]);
        let mut cover = cover.clone();
        let id = cover.id.clone();
        cover.name = name.clone();
        self.row(first, theme)
            .child(cover_mark(None, theme))
            .child(Self::words(
                Self::plain_name(name.into(), theme),
                meta.into(),
                theme,
            ))
            .child(
                btn(
                    key("cover-add", &id),
                    add,
                    Look::Default,
                    true,
                    false,
                    None,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        let cover = cover.clone();
                        this.focus_next = Some(format!("name-{}", cover.id));
                        this.lueur.update(cx, |l, cx| l.add_covers(vec![cover], cx));
                        cx.notify();
                    }),
                )
                .aria_label(SharedString::from(label)),
            )
            .into_any_element()
    }

    /// A hub waiting to be paired, and its pairing while it is under way.
    fn hub_row(
        &mut self,
        first: bool,
        hub: &CoverHub,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let brand = family_name(hub.family);
        let name: SharedString = if hub.name.trim().is_empty() {
            brand.into()
        } else {
            hub.name.trim().to_string().into()
        };
        let joining = self.joining.as_ref().is_some_and(|j| j.hub.id == hub.id);
        let focus = self.handle(&format!("pair-{}", hub.id), true, cx);
        let meta = format!("{brand}, {}", t(cx, "needs_pairing"));
        let what = t(cx, "pair");
        let label = fill(&t(cx, "labelled"), &[("name", &name), ("what", &what)]);
        let own = hub.clone();
        let row = self
            .row(first, theme)
            .child(cover_mark(None, theme))
            .child(Self::words(
                Self::plain_name(name, theme),
                meta.into(),
                theme,
            ))
            .when(!joining, |d| {
                d.child(
                    btn(
                        key("cover-pair", &hub.id),
                        what,
                        Look::Default,
                        true,
                        false,
                        None,
                        theme,
                        cx.listener(move |this, _, window, cx| this.join(own.clone(), window, cx)),
                    )
                    .aria_label(SharedString::from(label))
                    .track_focus(&focus),
                )
            });
        if !joining {
            return row.into_any_element();
        }
        div()
            .child(row)
            .children(self.join_form(theme, cx))
            .into_any_element()
    }

    /// What the brand asks for, the field or the countdown, and what went
    /// wrong.
    fn join_form(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let cancel = self.handle("cancel", true, cx);
        let lang = self.lueur.read(cx).lang();
        let j = self.joining.as_ref()?;
        let family = j.hub.family;
        let asking = matches!(j.step, Step::Waiting(_));
        let left = match j.step {
            Step::Waiting(Some(until)) => {
                Some(until.saturating_duration_since(Instant::now()).as_secs() + 1)
            }
            _ => None,
        };
        let failed = match &j.step {
            Step::Failed(e) if e.code == "pair_waiting" => Some(t(cx, "cover_pair_expired")),
            Step::Failed(e) => Some(error_text(lang, e).into()),
            _ => None,
        };
        let status = asking.then(|| {
            let words: SharedString = match left {
                Some(n) => fill(&t(cx, "pair_left"), &[("n", &n.to_string())]).into(),
                None => t(cx, "pair_checking"),
            };
            div()
                .flex()
                .items_center()
                .gap(px(size::S2))
                .text_color(theme.text_2)
                .child(spinner(
                    "cover-pair-spin",
                    13.0,
                    theme.text_3,
                    cx.reduce_motion(),
                ))
                .child(words)
        });
        let form = div()
            .flex()
            .flex_col()
            .gap(px(size::S3))
            // Under the hub's name.
            .pl(px(size::S4 + 28.0 + size::S3))
            .pr(px(size::S4))
            .pb(px(size::S4))
            .text_size(px(size::T_MD))
            .text_color(theme.text)
            .child(
                div()
                    .id("cover-pair-how")
                    .role(Role::Status)
                    .aria_label(t(cx, how_key(family)))
                    .child(t(cx, how_key(family))),
            )
            .when_some(j.secret.clone(), |d, input| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(size::S3))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child(t(cx, secret_key(family))),
                        )
                        .child(div().w(px(260.0)).child(input)),
                )
            })
            .children(status)
            .when_some(failed, |d, text: SharedString| {
                d.child(
                    div()
                        .id("cover-pair-problem")
                        .role(Role::Alert)
                        .aria_label(text.clone())
                        .flex()
                        .items_center()
                        .gap(px(size::S2))
                        .text_color(theme.danger)
                        .child(ui::icon("alert", 13.0, false, theme.danger))
                        .child(div().flex_1().min_w_0().child(text)),
                )
            })
            .child(
                div()
                    .flex()
                    .gap(px(size::S2))
                    .child(
                        btn(
                            "cover-pair-cancel",
                            t(cx, "tuya_cancel"),
                            Look::Plain,
                            false,
                            false,
                            None,
                            theme,
                            cx.listener(|this, _, _, cx| this.leave(cx)),
                        )
                        .track_focus(&cancel),
                    )
                    .when(j.secret.is_some() || !asking, |d| {
                        d.child(btn(
                            "cover-pair-go",
                            t(
                                cx,
                                if j.secret.is_some() {
                                    "pair"
                                } else {
                                    "cover_retry"
                                },
                            ),
                            Look::Primary,
                            false,
                            asking,
                            None,
                            theme,
                            cx.listener(|this, _, _, cx| this.ask(cx)),
                        ))
                    }),
            );
        Some(form.into_any_element())
    }

    /// Which curtains work, and what each brand needs first.
    fn help(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let open = self.help_open;
        let items = [
            "cover_tip_somfy",
            "cover_tip_motion",
            "cover_tip_tuya",
            "cover_tip_hubs",
            "cover_tip_open",
            "cover_tip_not",
        ]
        .map(|k| {
            div()
                .flex()
                .gap(px(size::S2))
                .child(
                    div()
                        .mt(px(8.0))
                        .size(px(4.0))
                        .flex_none()
                        .rounded_full()
                        .bg(theme.text_3),
                )
                .child(div().flex_1().min_w_0().child(t(cx, k)))
        });
        div()
            .border_t_1()
            .border_color(theme.separator)
            .child(
                div().px(px(size::S4)).py(px(size::S3)).child(
                    disclosure(
                        "covers-help",
                        t(cx, "covers_help"),
                        open,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.help_open = !this.help_open;
                            cx.notify();
                        }),
                    )
                    .text_size(px(size::T_MD))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text),
                ),
            )
            .when(open, |c| {
                c.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(size::S2))
                        .pl(px(size::S4 + 22.0))
                        .pr(px(size::S5))
                        .pb(px(size::S4))
                        .text_size(px(size::T_MD))
                        .text_color(theme.text_2)
                        .children(items),
                )
            })
            .into_any_element()
    }
}

/// What a family's secret is called.
fn secret_key(family: Family) -> &'static str {
    if family == Family::Somfy {
        "cover_token"
    } else {
        "cover_key"
    }
}

/// How the hub of `family` is paired.
fn how_key(family: Family) -> &'static str {
    match family {
        Family::Somfy => "cover_how_somfy",
        Family::Motion => "cover_how_motion",
        Family::Bond => "cover_how_bond",
        _ => "cover_how_button",
    }
}

impl Render for CoversPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *theme(cx);
        let head = self.handle("head", false, cx);
        let (own, lang) = {
            let l = self.lueur.read(cx);
            (l.config.covers.clone(), l.lang())
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        for cover in &own {
            let row = self.own_row(rows.is_empty(), cover, &theme, cx);
            rows.push(row);
        }
        for hub in self.waiting.clone() {
            let row = self.hub_row(rows.is_empty(), &hub, &theme, cx);
            rows.push(row);
        }
        let mut taken: Vec<String> = own.iter().map(|c| c.name.clone()).collect();
        for cover in self.found.clone() {
            if own.iter().any(|c| c.id == cover.id) {
                continue;
            }
            let name = name_or_number(lang, &cover.name, &taken);
            taken.push(name.clone());
            let row = self.found_row(rows.is_empty(), &cover, name, &theme, cx);
            rows.push(row);
        }
        if rows.is_empty() {
            let text = if self.searching {
                "covers_searching"
            } else if self.searched {
                "covers_none"
            } else {
                "covers_first"
            };
            rows.push(
                div()
                    .px(px(size::S4))
                    .py(px(size::S4))
                    .text_size(px(size::T_MD))
                    .text_color(theme.text_2)
                    .child(t(cx, text))
                    .into_any_element(),
            );
        }
        let busy = self.searching.then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(size::S2))
                .child(spinner(
                    "covers-spin",
                    12.0,
                    theme.text_3,
                    cx.reduce_motion(),
                ))
                .child(note(t(cx, "searching"), &theme))
                .into_any_element()
        });
        let help = self.help(&theme, cx);
        // The keyboard goes where the panel sent it, now that the place it
        // goes to has its handle.
        if let Some(key) = self.focus_next.take() {
            let handle = self.handle(&key, false, cx);
            handle.focus(window, cx);
        }
        div()
            .child(group_head(
                "covers-title",
                t(cx, "covers"),
                Some(&head),
                busy,
                &theme,
            ))
            .child(ui::card(&theme).children(rows).child(help))
    }
}
