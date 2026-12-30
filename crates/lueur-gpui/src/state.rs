//! What the window shows, and the actions every page shares.
//!
//! One entity, [`Lueur`], holds the window's copy of the config and of what
//! plays; the pages read it and call its actions. An action runs the shell's
//! command on the background executor (bulbs and the network block), then
//! brings the copy up to date on the window's thread. The shell's events do
//! the same for changes made elsewhere: the tray, automatic mode, the sleep
//! timer, a bulb that dropped. What only one page needs lives in that page.

use crate::covers::Covers;
use crate::i18n::{self, Lang};
use gpui::{App, AppContext, Context, Entity, Global, SharedString, Task, Window};
use lueur_core::config::AppConfig;
use lueur_shell::error::{AppError, AppResult};
use lueur_shell::identity::Unverified;
use lueur_shell::service::{self, EffectStatus};
use lueur_shell::share::{self, ShareStatus};
use lueur_shell::sleep::Status as SleepStatus;
use lueur_shell::{Event, Shell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The pages of the sidebar, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Lighting,
    Covers,
    Room,
    Devices,
    Share,
    Settings,
}

impl View {
    pub const ALL: [View; 6] = [
        View::Lighting,
        View::Covers,
        View::Room,
        View::Devices,
        View::Share,
        View::Settings,
    ];

    /// The key of its name in the catalogs.
    pub fn label_key(self) -> &'static str {
        match self {
            View::Lighting => "nav_lighting",
            View::Covers => "nav_covers",
            View::Room => "nav_room",
            View::Devices => "nav_devices",
            View::Share => "nav_share",
            View::Settings => "nav_settings",
        }
    }

    /// Its icon, by the name `assets/icons` gives it.
    pub fn icon(self) -> &'static str {
        match self {
            View::Lighting => "home",
            View::Covers => "blinds",
            View::Room => "plan",
            View::Devices => "plug",
            View::Share => "share",
            View::Settings => "sliders",
        }
    }
}

/// What a toast's button does.
pub type ToastAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// The page the window opens on: Lighting, or in a development build the
/// one `LUEUR_START_VIEW` names (lighting, covers, room, devices, share,
/// settings), to picture a page with `scripts/dev/snap.ps1`.
fn start_view() -> View {
    let wanted = cfg!(debug_assertions)
        .then(|| std::env::var("LUEUR_START_VIEW").ok())
        .flatten();
    match wanted.as_deref() {
        Some("covers") => View::Covers,
        Some("room") => View::Room,
        Some("devices") => View::Devices,
        Some("share") => View::Share,
        Some("settings") => View::Settings,
        _ => View::Lighting,
    }
}

/// A message the window shows for a moment, or until closed for an error.
#[derive(Clone)]
pub struct Toast {
    pub id: u64,
    pub error: bool,
    pub text: SharedString,
    /// The untranslated technical cause, shown on request.
    pub detail: Option<SharedString>,
    pub action: Option<(SharedString, ToastAction)>,
    /// The page its button opens: once there, there is nothing left to say.
    pub leads: Option<View>,
    /// How many times the same message came, when more than once.
    pub count: usize,
}

/// At most this many toasts show at once.
const MAX_TOASTS: usize = 4;
/// How long a slider waits before the config is written, so a drag does
/// not hammer the disk.
const SAVE_DELAY: Duration = Duration::from_millis(250);
/// How often what plays is asked again while the window is open.
const POLL: Duration = Duration::from_secs(4);

pub struct Lueur {
    pub shell: Arc<Shell>,
    /// The config, without its credentials.
    pub config: AppConfig,
    pub status: EffectStatus,
    pub view: View,
    /// The sleep timer, and when it was last heard of (to count down).
    pub sleep: Option<(SleepStatus, Instant)>,
    /// The version an update installed, a restart away.
    pub update_ready: Option<String>,
    /// Paired devices the last search could not vouch for.
    pub unverified: Vec<Unverified>,
    /// Unverified devices answered "not mine" this session.
    pub dismissed_devices: Vec<String>,
    /// Where the curtains and shutters stand, and what a search found.
    pub covers: Covers,
    /// Another page asked for the Smart Life sign-in, which the Devices page
    /// opens as it shows.
    pub tuya_asked: bool,
    /// Bulbs or their keys came from elsewhere: the Devices page looks at the
    /// network again.
    pub search_asked: bool,
    pub toasts: Vec<Toast>,
    toast_seq: u64,
    toast_timers: Vec<(u64, Task<()>)>,
    /// True while the effect is being started or stopped.
    pub busy: bool,
    /// The mood or mode being switched to, while it starts.
    pub pending: Option<String>,
    /// The lights effects and moods go to; none picked means the whole room.
    pub target: Vec<String>,
    /// The light selected on the plan, shared so other pages can deep-link.
    pub selected_light: Option<String>,
    /// Lights whose power is being switched.
    pub power_busy: Vec<String>,
    /// True while something on the room's plan is being dragged. The
    /// effects restart on a changed room only once the drag ends.
    pub arranging: bool,
    /// What the Share page shows, as last asked of the shell, and when: the
    /// time this computer stays visible counts down from there.
    pub share: ShareStatus,
    pub share_at: Instant,
    /// How many bulbs this computer would send; none until first asked.
    pub share_ready: Option<Count>,
    /// True once the share status was read once, so the offers already
    /// waiting at launch are not announced as news.
    share_known: bool,
    save: Option<Task<()>>,
    _poll: Option<Task<()>>,
}

/// The app's one [`Lueur`].
pub struct Model(pub Entity<Lueur>);

impl Global for Model {}

/// The app's one [`Lueur`].
pub fn model(cx: &App) -> Entity<Lueur> {
    cx.global::<Model>().0.clone()
}

impl Lueur {
    pub fn new(shell: Arc<Shell>, cx: &mut Context<Self>) -> Self {
        let config = service::get_config(&shell).unwrap_or_default();
        let status = service::effect_status(&shell);
        let sleep = service::sleep_timer(&shell).map(|s| (s, Instant::now()));
        // What plays, asked again now and then: a bulb may drop without a
        // word. Only while a window shows it.
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let alive = this.update(cx, |this, cx| {
                    if !cx.windows().is_empty() {
                        this.refresh_status(cx);
                        this.poll_covers(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        Lueur {
            update_ready: shell.update_ready(),
            shell,
            config,
            status,
            view: start_view(),
            sleep,
            unverified: Vec::new(),
            dismissed_devices: Vec::new(),
            covers: Covers::default(),
            tuya_asked: false,
            search_asked: false,
            toasts: Vec::new(),
            toast_seq: 0,
            toast_timers: Vec::new(),
            busy: false,
            pending: None,
            target: Vec::new(),
            selected_light: None,
            power_busy: Vec::new(),
            arranging: false,
            share: ShareStatus::default(),
            share_at: Instant::now(),
            share_ready: None,
            share_known: false,
            save: None,
            _poll: Some(poll),
        }
    }

    pub fn lang(&self) -> Lang {
        Lang::resolve(self.config.interface.language)
    }

    pub fn t(&self, key: &str) -> SharedString {
        i18n::text(self.lang(), key)
    }

    /// Run a shell command off the window's thread, then `done` with its
    /// result on it. A failure is shown as an error toast.
    pub fn run<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&Arc<Shell>) -> AppResult<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.run_then(cx, job, move |this, result, cx| match result {
            Ok(value) => done(this, value, cx),
            Err(e) => this.fail(&e, cx),
        });
    }

    /// [`Lueur::run`], handing `done` the result whatever it is.
    pub fn run_then<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&Arc<Shell>) -> AppResult<T> + Send + 'static,
        done: impl FnOnce(&mut Self, AppResult<T>, &mut Context<Self>) + 'static,
    ) {
        let shell = Arc::clone(&self.shell);
        cx.spawn(async move |this, cx| {
            // A command that panics comes back as an error: unwound out of
            // the executor's thread it would end the app at once, bulbs not
            // handed back, and the page would be left waiting on its
            // "busy" or "pending" mark. The panic itself is in the log.
            let result = cx
                .background_executor()
                .spawn(async move {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&shell)))
                        .unwrap_or_else(|_| Err(AppError::internal("a command panicked")))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                done(this, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Change the config and save it a moment later, so a dragged slider
    /// saves once it rests. A running effect picks up what it can live.
    pub fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut AppConfig)) {
        let lang = self.lang();
        change(&mut self.config);
        if self.lang() != lang {
            apply_language(self.lang(), &self.shell, cx);
        }
        cx.notify();
        // Replacing the task drops, and so cancels, the save it supersedes.
        self.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |this, cx| this.save_now(cx));
        }));
    }

    /// Write the config now.
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.save_then(cx, |_, _| {});
    }

    /// Write the config now, then do `then` with the shell knowing it.
    pub fn save_then(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        self.save = None;
        let config = self.config.clone();
        self.run_then(
            cx,
            move |s| service::save_config(s, config),
            |this, result, cx| {
                if let Err(e) = result {
                    this.fail(&e, cx);
                }
                then(this, cx);
            },
        );
    }

    /// Show an error from the shell.
    pub fn fail(&mut self, e: &AppError, cx: &mut Context<Self>) {
        log::warn!("{e}");
        let text = i18n::error_text(self.lang(), e).into();
        self.toast(true, text, e.detail.clone().map(Into::into), None, cx);
    }

    /// Show a piece of information for a few seconds.
    pub fn inform(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast(false, text.into(), None, None, cx);
    }

    /// [`Lueur::inform`] with a button, "Undo" say: it stays a while longer.
    pub fn inform_with(
        &mut self,
        text: impl Into<SharedString>,
        label: SharedString,
        action: ToastAction,
        cx: &mut Context<Self>,
    ) {
        self.toast(false, text.into(), None, Some((label, action)), cx);
    }

    /// [`Lueur::inform`] with a button that opens `view`. It goes by itself
    /// once that page shows, however the user got there.
    pub fn inform_toward(
        &mut self,
        text: impl Into<SharedString>,
        label: SharedString,
        view: View,
        cx: &mut Context<Self>,
    ) {
        let open: ToastAction = Rc::new(move |_, cx| {
            model(cx).update(cx, |l, cx| l.show(view, cx));
        });
        self.inform_with(text, label, open, cx);
        if let Some(toast) = self.toasts.last_mut() {
            toast.leads = Some(view);
        }
    }

    /// Errors stay until closed; information goes by itself. The same
    /// message again counts up on the toast showing. Past the limit the
    /// oldest information goes first; information never pushes out an error.
    fn toast(
        &mut self,
        error: bool,
        text: SharedString,
        detail: Option<SharedString>,
        action: Option<(SharedString, ToastAction)>,
        cx: &mut Context<Self>,
    ) {
        let life = Duration::from_millis(if action.is_some() { 7000 } else { 3600 });
        if action.is_none()
            && let Some(same) = self.toasts.iter_mut().find(|t| {
                t.action.is_none() && t.error == error && t.text == text && t.detail == detail
            })
        {
            same.count += 1;
            let id = same.id;
            if !error {
                self.count_down(id, life, cx);
            }
            cx.notify();
            return;
        }
        while self.toasts.len() >= MAX_TOASTS {
            let oldest = self
                .toasts
                .iter()
                .find(|t| !t.error)
                .or(if error { self.toasts.first() } else { None })
                .map(|t| t.id);
            match oldest {
                Some(id) => self.dismiss(id, cx),
                None => break,
            }
        }
        self.toast_seq += 1;
        let id = self.toast_seq;
        self.toasts.push(Toast {
            id,
            error,
            text,
            detail,
            action,
            leads: None,
            count: 1,
        });
        if !error {
            self.count_down(id, life, cx);
        }
        cx.notify();
    }

    fn count_down(&mut self, id: u64, life: Duration, cx: &mut Context<Self>) {
        self.toast_timers.retain(|(t, _)| *t != id);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(life).await;
            let _ = this.update(cx, |this, cx| this.dismiss(id, cx));
        });
        self.toast_timers.push((id, task));
    }

    /// Hold a toast while it is pointed at, or let it go on with a moment
    /// left to finish reading.
    pub fn hold_toast(&mut self, id: u64, held: bool, cx: &mut Context<Self>) {
        let Some(toast) = self.toasts.iter().find(|t| t.id == id) else {
            return;
        };
        if toast.error {
            return;
        }
        if held {
            self.toast_timers.retain(|(t, _)| *t != id);
        } else {
            self.count_down(id, Duration::from_secs(2), cx);
        }
    }

    pub fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        self.toasts.retain(|t| t.id != id);
        self.toast_timers.retain(|(t, _)| *t != id);
        cx.notify();
    }

    pub fn show(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view != view {
            self.view = view;
            self.toasts.retain(|t| t.leads != Some(view));
            // Computers come and go on the network: the Share page opens
            // on what is there now.
            if view == View::Share {
                self.refresh_share(cx);
            }
            self.poll_covers(cx);
            cx.notify();
        }
    }

    /// Ask the shell again what plays.
    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |s| Ok(service::effect_status(s)),
            |this, status, _| this.status = status,
        );
    }

    /// Ask the shell again what the Share page shows. An offer that came in
    /// while another page shows is announced, with a way to it.
    pub fn refresh_share(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |s| {
                let ready = share::to_send(s).map(|g| Count::of(&g)).ok();
                Ok((share::status(s), ready))
            },
            |this, (status, ready), cx| {
                let news: Vec<(String, Count)> = status
                    .offers
                    .iter()
                    .filter(|o| !this.share.offers.iter().any(|x| x.id == o.id))
                    .map(|o| (o.host.clone(), Count::of(&o.gift)))
                    .collect();
                let announce = this.share_known && this.view != View::Share;
                this.share = status;
                this.share_at = Instant::now();
                if ready.is_some() {
                    this.share_ready = ready;
                }
                this.share_known = true;
                if announce {
                    for (host, n) in news {
                        let text = offer_title(this.lang(), &host, n);
                        let label = this.t("share_see");
                        this.inform_toward(text, label, View::Share, cx);
                    }
                }
            },
        );
    }

    /// How long this computer stays visible from now, if it is.
    pub fn visible_left(&self) -> Option<Duration> {
        self.share
            .visible_left
            .map(|left| left.saturating_sub(self.share_at.elapsed()))
    }

    /// Read the config again: the tray, a mood or the natural light changed
    /// what the lights were set to. An edit not saved yet stays.
    pub fn reload_config(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |s| service::get_config(s),
            |this, config, cx| {
                if this.save.is_none() {
                    this.set_config(config, cx);
                } else {
                    this.config.states = config.states;
                    this.config.natural = config.natural;
                    this.config.natural_scale = config.natural_scale;
                    this.config.modes = config.modes;
                    this.config.pairings = config.pairings;
                    // Where a search reached them, not their names, which
                    // an edit may be changing.
                    lueur_shell::covers::keep_reached(&mut this.config.covers, &config.covers);
                }
            },
        );
    }

    /// Take a config the shell sent back, and follow its language.
    pub fn set_config(&mut self, config: AppConfig, cx: &mut Context<Self>) {
        let lang = self.lang();
        self.config = config;
        if self.lang() != lang {
            apply_language(self.lang(), &self.shell, cx);
        }
        cx.notify();
    }

    /// The ambilight starts, or every effect stops: the tray's first item
    /// and Ctrl+Enter.
    pub fn toggle_effect(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        let running = self.status.running;
        self.run_then(
            cx,
            move |s| {
                if running {
                    service::stop_effect(s, None)?;
                    Ok(service::effect_status(s))
                } else {
                    service::start_effect(s, None)
                }
            },
            |this, result, cx| {
                this.busy = false;
                match result {
                    Ok(status) => this.status = status,
                    Err(e) => this.fail(&e, cx),
                }
                this.reload_config(cx);
            },
        );
    }

    /// Switch one light on or off.
    pub fn set_light_power(&mut self, light_id: String, on: bool, cx: &mut Context<Self>) {
        if self.power_busy.contains(&light_id) {
            return;
        }
        // Shown at once; the shell's copy is read again once the bulb has it.
        self.config.states.entry(light_id.clone()).or_default().on = on;
        self.power_busy.push(light_id.clone());
        cx.notify();
        let id = light_id.clone();
        self.run_then(
            cx,
            move |s| {
                service::set_light_power(s, &id, on)?;
                service::get_config(s)
            },
            move |this, result, cx| {
                this.power_busy.retain(|l| *l != light_id);
                match result {
                    Ok(config) => this.set_config(config, cx),
                    Err(e) => {
                        this.fail(&e, cx);
                        this.reload_config(cx);
                    }
                }
            },
        );
    }

    /// An event from the shell, on the window's thread.
    pub fn handle(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::EffectChanged(error) => {
                if let Some(e) = error {
                    self.fail(&e, cx);
                }
                self.refresh_status(cx);
            }
            Event::LightsChanged => self.reload_config(cx),
            Event::AutoStarted => {
                let text = self.t("auto_started");
                self.inform(text, cx);
            }
            Event::DevicesUnverified(list) => self.unverified = list,
            Event::SleepChanged(status) => self.sleep = status.map(|s| (s, Instant::now())),
            Event::UpdateReady(version) => self.update_ready = Some(version),
            Event::ShareChanged => self.refresh_share(cx),
            // The app's, not the window's: see `app::handle`.
            Event::TrayStale { .. } | Event::FocusMain => {}
        }
        cx.notify();
    }
}

/// How many of each what one sends or is offered holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    pub bulbs: usize,
    pub covers: usize,
}

impl Count {
    pub fn of(gift: &share::Gift) -> Self {
        Count {
            bulbs: gift.bulbs.len(),
            covers: gift.covers.len(),
        }
    }
}

/// "PC-SALON sends you 3 bulbs and 2 curtains", the heading of an offer and
/// its toast.
pub fn offer_title(lang: Lang, host: &str, n: Count) -> String {
    let bulbs = (n.bulbs > 0).then(|| i18n::counted(lang, "share_offer_bulbs", n.bulbs));
    let covers = (n.covers > 0).then(|| i18n::counted(lang, "share_offer_covers", n.covers));
    let what: Vec<String> = bulbs.into_iter().chain(covers).collect();
    i18n::fill(
        &i18n::text(lang, "share_offer_title"),
        &[
            ("host", host),
            ("what", &what.join(&i18n::text(lang, "share_and"))),
        ],
    )
}

/// Speak `lang`, and tell the shell so the tray does too.
pub fn apply_language(lang: Lang, shell: &Arc<Shell>, cx: &mut App) {
    cx.set_global(lang);
    let shell = Arc::clone(shell);
    cx.background_spawn(async move {
        if let Err(e) = service::set_ui_language(&shell, lang.code()) {
            log::warn!("cannot tell the tray the language: {e}");
        }
    })
    .detach();
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_is_the_last_page() {
        // The sidebar sets the last page apart, at its foot: it must be
        // Settings, not a page of the room.
        assert_eq!(View::ALL.last(), Some(&View::Settings));
    }

    #[test]
    fn the_curtains_come_right_under_the_lighting() {
        assert_eq!(View::ALL[..2], [View::Lighting, View::Covers]);
    }

    #[test]
    fn an_offer_says_what_it_holds_and_no_more() {
        let says = |lang, bulbs, covers| offer_title(lang, "PC", Count { bulbs, covers });
        assert_eq!(says(Lang::En, 3, 0), "PC sends you 3 bulbs");
        assert_eq!(says(Lang::En, 0, 1), "PC sends you 1 curtain");
        assert_eq!(says(Lang::En, 1, 2), "PC sends you 1 bulb and 2 curtains");
        assert_eq!(
            says(Lang::Fr, 2, 1),
            "PC vous envoie 2 ampoules et 1 rideau"
        );
    }
}
