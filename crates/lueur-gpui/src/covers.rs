//! The curtains and shutters as the window follows them: where each stands,
//! where it was last sent, and the actions the pages share.
//!
//! A motor takes most of a minute to travel, and many hubs only say where
//! it is once it has stopped. So a cover sent somewhere is shown on its way
//! there until its hub says it arrived, or enough time has passed.

use crate::i18n::{self, Lang};
use crate::state::{Lueur, View};
use gpui::{Context, SharedString, Task};
use lueur_core::cover::{Cover, CoverCommand, CoverState, Family};
use lueur_shell::service;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

/// How long a cover is taken to be on its way without word from its hub.
const TRAVEL: Duration = Duration::from_secs(45);
/// How often the covers at rest are asked where they stand while a page
/// shows them.
const EVERY: Duration = Duration::from_secs(30);
/// How long the slider rests before the motor is sent: it would otherwise
/// start and stop all along a drag.
const REST: Duration = Duration::from_millis(500);

/// Where a cover was last sent.
#[derive(Clone, Copy)]
struct Sent {
    to: u8,
    at: Instant,
    /// Whether its hub has said since that it moves.
    started: bool,
}

impl Sent {
    fn now(to: u8) -> Self {
        Sent {
            to,
            at: Instant::now(),
            started: false,
        }
    }
}

/// What the window knows of the covers.
#[derive(Default)]
pub struct Covers {
    states: BTreeMap<String, CoverState>,
    sent: HashMap<String, Sent>,
    /// When they were last asked where they stand, and whether an answer is
    /// on its way.
    asked: Option<Instant>,
    asking: bool,
    answered: bool,
    /// The covers added since, not asked about yet.
    fresh: Vec<String>,
    /// The slider moves waiting for the pointer to rest.
    waiting: HashMap<String, Task<()>>,
}

/// What a cover does now, to show and to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// Not heard from yet.
    Asking,
    /// Its hub did not answer.
    Silent,
    /// It answers, but never says where it is.
    Unsaid,
    /// On its way, to this opening when known.
    Moving(Option<u8>),
    At(u8),
}

impl Covers {
    pub fn doing(&self, id: &str) -> Doing {
        let state = self.states.get(id);
        if let Some(sent) = self.sent.get(id)
            && state.is_none_or(|s| s.position.is_some())
        {
            return Doing::Moving(Some(sent.to));
        }
        match state {
            None if self.answered && !self.fresh.iter().any(|f| f == id) => Doing::Silent,
            None => Doing::Asking,
            Some(CoverState { moving: true, .. }) => Doing::Moving(None),
            Some(CoverState {
                position: Some(p), ..
            }) => Doing::At(*p),
            Some(_) => Doing::Unsaid,
        }
    }

    /// The opening to draw: where it is going, else where it is.
    pub fn opening(&self, id: &str) -> Option<u8> {
        self.sent
            .get(id)
            .map(|s| s.to)
            .or_else(|| self.states.get(id)?.position)
    }

    /// Take the states a search or a question brought back.
    fn take(&mut self, states: BTreeMap<String, CoverState>, now: Instant) {
        self.sent.retain(|id, sent| {
            if now.saturating_duration_since(sent.at) >= TRAVEL {
                return false;
            }
            match states.get(id) {
                Some(CoverState {
                    position: Some(p),
                    moving,
                }) => {
                    // Still again after it was seen moving: it arrived, or
                    // was stopped on the way by another remote.
                    let stopped = sent.started && !*moving;
                    sent.started |= *moving;
                    !stopped && (*moving || p.abs_diff(sent.to) > 2)
                }
                _ => true,
            }
        });
        self.states = states;
        self.answered = true;
        self.fresh.clear();
    }
}

/// What a cover is doing, in words.
pub fn doing_text(lang: Lang, doing: Doing) -> SharedString {
    let t = |key| i18n::text(lang, key);
    match doing {
        Doing::Asking => t("pair_checking"),
        Doing::Silent => t("cover_silent"),
        Doing::Unsaid => t("cover_unsaid"),
        Doing::Moving(_) => t("cover_moving"),
        Doing::At(100) => t("cover_open"),
        Doing::At(0) => t("cover_closed"),
        Doing::At(p) => i18n::fill(
            &t("cover_at"),
            &[("n", &i18n::pct(lang, f32::from(p) / 100.0))],
        )
        .into(),
    }
}

/// A family's brand name, the same in every language.
pub fn family_name(family: Family) -> &'static str {
    match family {
        Family::Somfy => "Somfy TaHoma",
        Family::Tuya => "Smart Life",
        Family::Shelly => "Shelly",
        Family::Dirigera => "IKEA DIRIGERA",
        Family::PowerView => "PowerView",
        Family::Motion => "Motion Blinds",
        Family::Bond => "Bond",
    }
}

/// `name`, or a numbered one that no cover in `taken` has.
pub fn name_or_number(lang: Lang, name: &str, taken: &[String]) -> String {
    let name = name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    let pattern = i18n::text(lang, "cover_n");
    (1..)
        .map(|n: usize| i18n::fill(&pattern, &[("n", &n.to_string())]))
        .find(|n| !taken.contains(n))
        .unwrap_or_default()
}

impl Lueur {
    /// Ask the covers where they stand, when a page shows them and enough
    /// time has passed: every poll while one is on its way, seldom at rest.
    pub fn poll_covers(&mut self, cx: &mut Context<Self>) {
        let shown = matches!(self.view, View::Lighting | View::Bulbs);
        if !shown || self.config.covers.is_empty() {
            return;
        }
        let moving = !self.covers.sent.is_empty() || self.covers.states.values().any(|s| s.moving);
        let due = self.covers.asked.is_none_or(|at| at.elapsed() >= EVERY);
        if moving || due {
            self.refresh_covers(cx);
        }
    }

    /// Ask the covers where they stand now.
    pub fn refresh_covers(&mut self, cx: &mut Context<Self>) {
        if self.covers.asking || self.config.covers.is_empty() {
            return;
        }
        self.covers.asking = true;
        self.covers.asked = Some(Instant::now());
        self.run_then(
            cx,
            |s| service::cover_states(s),
            |this, result, _| {
                this.covers.asking = false;
                match result {
                    Ok(states) => this.covers.take(states, Instant::now()),
                    Err(e) => log::warn!("cannot ask the covers where they stand: {e}"),
                }
            },
        );
    }

    /// Send covers their commands, and say which did not take theirs.
    pub fn move_covers(&mut self, moves: Vec<(String, CoverCommand)>, cx: &mut Context<Self>) {
        if moves.is_empty() {
            return;
        }
        for (id, command) in &moves {
            // A later command wins over a slider still waiting to rest.
            self.covers.waiting.remove(id);
            let Some(cover) = self.config.covers.iter().find(|c| c.id == *id) else {
                continue;
            };
            let to = match command.for_cover(cover) {
                CoverCommand::Open => 100,
                CoverCommand::Close => 0,
                CoverCommand::Position(p) => p,
                CoverCommand::Stop => {
                    self.covers.sent.remove(id);
                    continue;
                }
            };
            self.covers.sent.insert(id.clone(), Sent::now(to));
        }
        cx.notify();
        let ids: Vec<String> = moves.iter().map(|(id, _)| id.clone()).collect();
        self.run_then(
            cx,
            move |s| service::move_covers(s, &moves),
            move |this, result, cx| {
                let missed = match result {
                    Ok(res) if res.failures.is_empty() => Vec::new(),
                    Ok(res) => {
                        let e = lueur_shell::error::AppError::new("cover_unreachable")
                            .subject(res.failures.join(", "));
                        this.fail(&e, cx);
                        res.failures
                    }
                    Err(e) => {
                        this.fail(&e, cx);
                        ids.iter().filter_map(|id| this.cover_name(id)).collect()
                    }
                };
                // One that did not hear is not on its way.
                for id in &ids {
                    if this.cover_name(id).is_some_and(|n| missed.contains(&n)) {
                        this.covers.sent.remove(id);
                    }
                }
                this.refresh_covers(cx);
            },
        );
    }

    fn cover_name(&self, id: &str) -> Option<String> {
        let cover = self.config.covers.iter().find(|c| c.id == id)?;
        Some(cover.name.clone())
    }

    /// Every cover of the room one way.
    pub fn move_all_covers(&mut self, command: CoverCommand, cx: &mut Context<Self>) {
        let moves = self
            .config
            .covers
            .iter()
            .map(|c| (c.id.clone(), command))
            .collect();
        self.move_covers(moves, cx);
    }

    /// Set how far a cover is open from its slider: shown at once, sent once
    /// the slider rests.
    pub fn slide_cover(&mut self, id: String, to: u8, cx: &mut Context<Self>) {
        self.covers.sent.insert(id.clone(), Sent::now(to));
        cx.notify();
        let key = id.clone();
        // Replacing the task drops, and so cancels, the one it supersedes.
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            let _ = this.update(cx, |this, cx| {
                this.move_covers(vec![(id, CoverCommand::Position(to))], cx);
            });
        });
        self.covers.waiting.insert(key, task);
    }

    /// Add covers to the room, each with a name.
    pub fn add_covers(&mut self, covers: Vec<Cover>, cx: &mut Context<Self>) {
        let lang = self.lang();
        self.covers
            .fresh
            .extend(covers.iter().map(|c| c.id.clone()));
        self.edit(cx, |c| {
            for mut cover in covers {
                if c.covers.iter().any(|x| x.id == cover.id) {
                    continue;
                }
                let taken: Vec<String> = c.covers.iter().map(|x| x.name.clone()).collect();
                cover.name = name_or_number(lang, &cover.name, &taken);
                c.covers.push(cover);
            }
        });
        // Saved now: the shell must know them to say where they stand.
        self.save_then(cx, |this, cx| {
            this.covers.asked = None;
            this.poll_covers(cx);
        });
    }

    /// Take the covers' states a search brought back.
    pub fn note_covers(&mut self, states: BTreeMap<String, CoverState>, cx: &mut Context<Self>) {
        for (id, state) in states {
            self.covers.states.insert(id, state);
        }
        cx.notify();
    }

    /// Where each cover stands or is going, for a scene to bring back.
    pub fn cover_openings(&self) -> BTreeMap<String, u8> {
        self.config
            .covers
            .iter()
            .filter_map(|c| Some((c.id.clone(), self.covers.opening(&c.id)?)))
            .collect()
    }

    /// Bring the covers of a scene back to where they stood. One that is
    /// there already is left alone: a motor is not for nothing.
    pub fn recall_covers(&mut self, openings: &BTreeMap<String, u8>, cx: &mut Context<Self>) {
        let moves = openings
            .iter()
            .filter(|(id, _)| self.config.covers.iter().any(|c| c.id == **id))
            .filter(|(id, to)| {
                self.covers
                    .opening(id)
                    .is_none_or(|now| now.abs_diff(**to) > 2)
            })
            .map(|(id, to)| (id.clone(), CoverCommand::Position(*to)))
            .collect();
        self.move_covers(moves, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(position: u8, moving: bool) -> BTreeMap<String, CoverState> {
        [(
            "a".to_string(),
            CoverState {
                position: Some(position),
                moving,
            },
        )]
        .into()
    }

    fn sent(to: u8, at: Instant) -> Covers {
        Covers {
            sent: [(
                "a".to_string(),
                Sent {
                    to,
                    at,
                    started: false,
                },
            )]
            .into(),
            ..Covers::default()
        }
    }

    #[test]
    fn a_cover_is_on_its_way_until_its_hub_says_it_arrived() {
        let start = Instant::now();
        let later = |s| start + Duration::from_secs(s);
        let mut covers = sent(100, start);
        // The hub still gives where it was.
        covers.take(at(0, false), later(2));
        assert_eq!(covers.doing("a"), Doing::Moving(Some(100)));
        covers.take(at(40, true), later(10));
        assert_eq!(covers.opening("a"), Some(100));
        covers.take(at(99, false), later(20));
        assert_eq!(covers.doing("a"), Doing::At(99));
    }

    #[test]
    fn a_cover_stopped_on_the_way_is_shown_where_it_stopped() {
        let start = Instant::now();
        let mut covers = sent(100, start);
        covers.take(at(20, true), start + Duration::from_secs(4));
        covers.take(at(45, false), start + Duration::from_secs(8));
        assert_eq!(covers.doing("a"), Doing::At(45));
    }

    #[test]
    fn a_cover_that_never_arrives_is_shown_where_it_is() {
        let start = Instant::now();
        let mut covers = sent(100, start);
        covers.take(at(30, false), start + TRAVEL);
        assert_eq!(covers.doing("a"), Doing::At(30));
    }

    #[test]
    fn silence_is_told_apart_from_a_motor_that_never_says() {
        let mut covers = Covers::default();
        assert_eq!(covers.doing("a"), Doing::Asking);
        covers.take(BTreeMap::new(), Instant::now());
        assert_eq!(covers.doing("a"), Doing::Silent);
        covers.states.insert("a".into(), CoverState::default());
        assert_eq!(covers.doing("a"), Doing::Unsaid);
    }

    #[test]
    fn an_unnamed_cover_gets_a_free_number() {
        let taken = ["Volet 1".to_string()];
        assert_eq!(name_or_number(Lang::Fr, " ", &taken), "Volet 2");
        assert_eq!(name_or_number(Lang::Fr, "Salon ", &taken), "Salon");
    }
}
