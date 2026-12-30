//! The curtains and shutters as the window follows them: where each stands,
//! where it was last sent, what a search found, and the actions on them.
//!
//! A motor takes most of a minute to travel, and many hubs only say where
//! it is once it has stopped. So a cover sent somewhere is shown on its way
//! there until its hub says it arrived, or enough time has passed.

use crate::i18n::{self, Lang, fill};
use crate::state::{Lueur, ToastAction, View, model};
use gpui::{App, Context, SharedString, Task, Window};
use lueur_core::cover::{Cover, CoverCommand, CoverHub, CoverState, Family};
use lueur_shell::covers::Standing;
use lueur_shell::service;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long a cover is taken to be on its way without word from its hub.
const TRAVEL: Duration = Duration::from_secs(45);
/// How often the covers at rest are asked where they stand while a page
/// shows them.
const EVERY: Duration = Duration::from_secs(30);
/// How long the slider rests before the motor is sent: it would otherwise
/// start and stop all along a drag.
const REST: Duration = Duration::from_millis(500);
/// How long a search listens.
const SEARCH_MS: u64 = 3000;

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
    resting: HashMap<String, Task<()>>,
    /// Those this computer has no pairing or key for.
    unlinked: Vec<String>,
    /// What the last search found, those of the room included.
    pub found: Vec<Cover>,
    /// The hubs it found waiting to be paired.
    pub waiting: Vec<CoverHub>,
    pub searching: bool,
    pub searched: bool,
    /// Another search was asked for while one ran: it follows, since what
    /// called for it, a hub paired or a sign-in, came too late for that one.
    again: Option<bool>,
}

/// What a cover does now, to show and to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// Not heard from yet.
    Asking,
    /// Its hub did not answer.
    Silent,
    /// Its hub is not paired with this computer.
    Unlinked,
    /// It answers, but never says where it is.
    Unsaid,
    /// On its way, to this opening when known.
    Moving(Option<u8>),
    At(u8),
}

/// The favourite position of a cover: one for each, wherever it is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Favorite {
    /// Kept here, for a motor that keeps none.
    Kept(u8),
    /// Kept by the motor, as Somfy's My, at this opening when it says.
    Motor(Option<u8>),
}

impl Favorite {
    pub fn position(self) -> Option<u8> {
        match self {
            Favorite::Kept(p) => Some(p),
            Favorite::Motor(p) => p,
        }
    }
}

impl Covers {
    /// The favourite of `cover`, if it has one. The motor's own comes first
    /// where it can be set, so its remote and Lueur never disagree; one that
    /// can only be recalled gives way to a position kept here.
    pub fn favorite(&self, cover: &Cover) -> Option<Favorite> {
        let preset = self.states.get(&cover.id).and_then(|s| s.preset);
        let own = preset.map(|p| Favorite::Motor(p.position));
        if preset.is_some_and(|p| p.settable) {
            return own;
        }
        cover
            .favorite
            .filter(|_| cover.positionable)
            .map(Favorite::Kept)
            .or(own)
    }

    /// Those this computer has no pairing or key for.
    pub fn unlinked(&self) -> &[String] {
        &self.unlinked
    }

    /// Whether the motor of `id` takes its favourite from here.
    pub fn keeps_its_own(&self, id: &str) -> bool {
        self.states
            .get(id)
            .and_then(|s| s.preset)
            .is_some_and(|p| p.settable)
    }

    pub fn doing(&self, id: &str) -> Doing {
        if self.unlinked.iter().any(|u| u == id) {
            return Doing::Unlinked;
        }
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

    /// Take the answer to where they stand.
    fn take(&mut self, Standing { states, unlinked }: Standing, now: Instant) {
        self.sent.retain(|id, sent| {
            if now.saturating_duration_since(sent.at) >= TRAVEL {
                return false;
            }
            match states.get(id) {
                Some(CoverState {
                    position: Some(p),
                    moving,
                    ..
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
        self.sent.retain(|id, _| !unlinked.contains(id));
        self.unlinked = unlinked;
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
        Doing::Unlinked => t("cover_unlinked"),
        Doing::Unsaid => t("cover_unsaid"),
        Doing::Moving(_) => t("cover_moving"),
        Doing::At(100) => t("cover_open"),
        Doing::At(0) => t("cover_closed"),
        Doing::At(p) => fill(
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
        .map(|n: usize| fill(&pattern, &[("n", &n.to_string())]))
        .find(|n| !taken.contains(n))
        .unwrap_or_default()
}

impl Lueur {
    /// Ask the covers where they stand, when a page that shows them does, or
    /// Lighting, whose scenes keep it, and enough time has passed: every poll while one
    /// is on its way, seldom at rest.
    pub fn poll_covers(&mut self, cx: &mut Context<Self>) {
        let shown = matches!(self.view, View::Lighting | View::Covers | View::Room);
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
        if self.config.covers.is_empty() {
            return;
        }
        if self.covers.asking {
            // What called for it may be too recent for that answer.
            self.covers.asked = None;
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
            if self.covers.unlinked.contains(id) {
                continue;
            }
            // A later command wins over a slider still waiting to rest.
            self.covers.resting.remove(id);
            let Some(cover) = self.config.covers.iter().find(|c| c.id == *id) else {
                continue;
            };
            let to = match command.for_cover(cover) {
                CoverCommand::Open => 100,
                CoverCommand::Close => 0,
                CoverCommand::Position(p) => p,
                CoverCommand::Favorite => {
                    let preset = self.covers.states.get(id).and_then(|s| s.preset);
                    match preset.and_then(|p| p.position) {
                        Some(p) => p,
                        // It never says where that is.
                        None => {
                            self.covers.sent.remove(id);
                            continue;
                        }
                    }
                }
                CoverCommand::KeepFavorite(_) => continue,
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

    /// What brings `cover` to its favourite, if it has one.
    fn to_favorite(&self, cover: &Cover) -> Option<(String, CoverCommand)> {
        let command = match self.covers.favorite(cover)? {
            Favorite::Kept(p) => CoverCommand::Position(p),
            Favorite::Motor(_) => CoverCommand::Favorite,
        };
        Some((cover.id.clone(), command))
    }

    /// Bring a cover to its favourite position.
    pub fn favorite_cover(&mut self, id: &str, cx: &mut Context<Self>) {
        let cover = self.config.covers.iter().find(|c| c.id == id);
        let moves = cover.and_then(|c| self.to_favorite(c));
        self.move_covers(moves.into_iter().collect(), cx);
    }

    /// Bring every cover that has a favourite to it. The others stay.
    pub fn favorite_all_covers(&mut self, cx: &mut Context<Self>) {
        let moves = self
            .config
            .covers
            .iter()
            .filter_map(|c| self.to_favorite(c))
            .collect();
        self.move_covers(moves, cx);
    }

    /// Make `to` the favourite of a cover, or forget the one kept here. A
    /// motor that keeps its own takes it, so its remote goes there too.
    pub fn keep_favorite(&mut self, id: &str, to: Option<u8>, cx: &mut Context<Self>) {
        let Some(cover) = self.config.covers.iter().find(|c| c.id == id) else {
            return;
        };
        let (name, before) = (cover.name.clone(), self.covers.favorite(cover));
        let id = id.to_string();
        if !self.covers.keeps_its_own(&id) {
            let before = cover.favorite;
            self.edit(cx, |c| {
                if let Some(cover) = c.covers.iter_mut().find(|c| c.id == id) {
                    cover.favorite = to;
                }
            });
            self.say_favorite("cover_favorite_kept", id, name, to, Some(before), cx);
            return;
        }
        let Some(to) = to else { return };
        let before = before.and_then(Favorite::position);
        let moves = vec![(id.clone(), CoverCommand::KeepFavorite(to))];
        self.run_then(
            cx,
            move |s| service::move_covers(s, &moves),
            move |this, result, cx| match result {
                Ok(res) if res.failures.is_empty() => {
                    // Shown at once: the box may take a while to say so.
                    if let Some(preset) = this
                        .covers
                        .states
                        .get_mut(&id)
                        .and_then(|s| s.preset.as_mut())
                    {
                        preset.position = Some(to);
                    }
                    let undo = before.map(Some);
                    this.say_favorite("cover_my_kept", id, name, Some(to), undo, cx);
                }
                Ok(res) => {
                    let e = lueur_shell::error::AppError::new("cover_unreachable")
                        .subject(res.failures.join(", "));
                    this.fail(&e, cx);
                }
                Err(e) => this.fail(&e, cx),
            },
        );
    }

    /// Say what the favourite of a cover is now. `undo` is what it was, when
    /// it can be given back.
    fn say_favorite(
        &mut self,
        what: &str,
        id: String,
        name: String,
        to: Option<u8>,
        undo: Option<Option<u8>>,
        cx: &mut Context<Self>,
    ) {
        let text = match to {
            Some(p) => {
                let n = i18n::pct(self.lang(), f32::from(p) / 100.0);
                fill(&self.t(what), &[("name", &name), ("n", &n)])
            }
            None => fill(&self.t("cover_favorite_dropped"), &[("name", &name)]),
        };
        match undo {
            Some(before) => {
                let undo = Rc::new(move |_: &mut Window, cx: &mut App| {
                    let id = id.clone();
                    model(cx).update(cx, |l, cx| l.keep_favorite(&id, before, cx));
                });
                let label = self.t("undo");
                self.inform_with(text, label, undo, cx);
            }
            None => self.inform(text, cx),
        }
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
        self.covers.resting.insert(key, task);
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

    pub fn rename_cover(&mut self, id: &str, name: String, cx: &mut Context<Self>) {
        self.edit(cx, |c| {
            if let Some(cover) = c.covers.iter_mut().find(|x| x.id == id) {
                cover.name = name;
            }
        });
    }

    /// Take a cover out of the room, with an undo in the toast.
    pub fn remove_cover(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(index) = self.config.covers.iter().position(|c| c.id == id) else {
            return;
        };
        let cover = self.config.covers[index].clone();
        self.edit(cx, |c| {
            c.covers.remove(index);
        });
        let text = fill(&self.t("cover_removed"), &[("name", &cover.name)]);
        let undo: ToastAction = Rc::new(move |_, cx| {
            let cover = cover.clone();
            model(cx).update(cx, |l, cx| {
                l.edit(cx, |c| {
                    if !c.covers.iter().any(|x| x.id == cover.id) {
                        c.covers.insert(index.min(c.covers.len()), cover);
                    }
                })
            });
        });
        let label = self.t("undo");
        self.inform_with(text, label, undo, cx);
    }

    /// Look for covers and hubs on the network. `quiet` keeps a failure of
    /// the search at launch from showing.
    pub fn search_covers(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if self.covers.searching {
            let before = self.covers.again.unwrap_or(true);
            self.covers.again = Some(before && quiet);
            return;
        }
        self.covers.searching = true;
        cx.notify();
        self.run_then(
            cx,
            |s| service::discover_covers(s, Some(SEARCH_MS)),
            move |this, result, cx| {
                this.covers.searching = false;
                match result {
                    Ok(found) => {
                        this.covers.searched = true;
                        this.covers.found = found.covers;
                        this.covers.waiting = found.waiting;
                        this.covers.states.extend(found.states);
                        // Those of the room may answer elsewhere now, and a
                        // hub paired since has linked its own.
                        this.reload_config(cx);
                        this.refresh_covers(cx);
                    }
                    Err(e) if quiet => log::warn!("cannot search for covers: {e}"),
                    Err(e) => {
                        // Still a search done: the page looks by itself
                        // until there was one.
                        this.covers.searched = true;
                        this.fail(&e, cx);
                    }
                }
                cx.notify();
                if let Some(quiet) = this.covers.again.take() {
                    this.search_covers(quiet, cx);
                }
            },
        );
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
            .filter(|(id, _)| !self.covers.unlinked.contains(id))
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

    fn at(position: u8, moving: bool) -> Standing {
        let states = [(
            "a".to_string(),
            CoverState {
                position: Some(position),
                moving,
                preset: None,
            },
        )]
        .into();
        Standing {
            states,
            unlinked: Vec::new(),
        }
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
        covers.take(Standing::default(), Instant::now());
        assert_eq!(covers.doing("a"), Doing::Silent);
        covers.states.insert("a".into(), CoverState::default());
        assert_eq!(covers.doing("a"), Doing::Unsaid);
    }

    #[test]
    fn a_cover_not_linked_here_says_so_and_never_moves() {
        let mut covers = sent(100, Instant::now());
        covers.take(
            Standing {
                states: BTreeMap::new(),
                unlinked: vec!["a".into()],
            },
            Instant::now(),
        );
        assert_eq!(covers.doing("a"), Doing::Unlinked);
        assert_eq!(covers.opening("a"), None);
        // Its hub paired since.
        covers.take(at(30, false), Instant::now());
        assert_eq!(covers.doing("a"), Doing::At(30));
    }

    #[test]
    fn a_cover_has_one_favourite_wherever_it_is_kept() {
        use lueur_core::cover::{CoverKind, Preset};
        let mut cover = Cover {
            id: "a".into(),
            hub: "h".into(),
            name: "Salon".into(),
            model: String::new(),
            ip: "192.168.1.2".into(),
            port: 8443,
            kind: CoverKind::Somfy { url: "x".into() },
            positionable: true,
            favorite: None,
        };
        let mut covers = Covers::default();
        let preset = |covers: &mut Covers, preset| {
            covers.states.insert(
                "a".into(),
                CoverState {
                    position: Some(0),
                    moving: false,
                    preset,
                },
            );
        };
        assert_eq!(covers.favorite(&cover), None);
        cover.favorite = Some(40);
        // Known even while its hub is silent.
        assert_eq!(covers.favorite(&cover), Some(Favorite::Kept(40)));
        // One the motor can only recall gives way, one it can be given wins.
        preset(&mut covers, Some(Preset::default()));
        assert_eq!(covers.favorite(&cover), Some(Favorite::Kept(40)));
        let my = Preset {
            position: Some(60),
            settable: true,
        };
        preset(&mut covers, Some(my));
        assert_eq!(covers.favorite(&cover), Some(Favorite::Motor(Some(60))));
        // A motor that takes no position cannot go to one kept here.
        cover.positionable = false;
        preset(&mut covers, None);
        assert_eq!(covers.favorite(&cover), None);
        preset(&mut covers, Some(Preset::default()));
        assert_eq!(covers.favorite(&cover), Some(Favorite::Motor(None)));
    }

    #[test]
    fn an_unnamed_cover_gets_a_free_number() {
        let taken = ["Volet 1".to_string()];
        assert_eq!(name_or_number(Lang::Fr, " ", &taken), "Volet 2");
        assert_eq!(name_or_number(Lang::Fr, "Salon ", &taken), "Salon");
    }
}
