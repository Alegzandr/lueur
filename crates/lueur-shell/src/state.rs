//! The application state the commands and the workers share.

use crate::auto;
use crate::covers;
use crate::error::{AppError, AppResult};
use crate::identity::Unverified;
use crate::manual::Manual;
use crate::peers;
use crate::runner;
use crate::share;
use crate::sleep;
use crate::vault::{self, Vault};
use lueur_core::config::{self, AppConfig};
use lueur_core::device::lease::{self, Leases};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

/// Everything the commands need, behind interior mutability so it can be
/// shared across threads.
pub struct AppState {
    pub data_dir: PathBuf,
    pub config: Mutex<AppConfig>,
    /// Where the credentials are kept on disk.
    vault: Mutex<Vault>,
    /// Paired bridges and controllers the last search heard where Lueur
    /// cannot vouch for them, waiting for the user's word.
    pub unverified: Mutex<Vec<Unverified>>,
    /// The curtain hubs whose button is being waited for.
    pub cover_challenges: covers::Challenges,
    /// The running effects, one per mode.
    pub effects: runner::Effects,
    /// Lights being set by hand.
    pub manual: Manual,
    /// Who started the running effect, for automatic mode.
    pub auto_owner: Mutex<auto::Owner>,
    /// When the lights go off by themselves, if the user asked.
    pub sleep: sleep::Timer,
    /// The bulbs other computers running Lueur drive, and ours (see
    /// `peers.rs`).
    pub leases: Arc<Leases>,
    /// The computers visible to share bulbs with, and the offers on the way
    /// in and out (see `share.rs`).
    pub share: share::Table,
    /// Language the interface resolved to ("en" or "fr"), reported by the
    /// frontend so the tray menu can match it.
    pub ui_language: Mutex<&'static str>,
}

impl AppState {
    /// Load state from disk (or defaults) for the given data directory.
    pub fn load(data_dir: PathBuf) -> Self {
        let config = config::load(&data_dir).unwrap_or_else(|e| {
            log::error!("failed to load config ({e}); using defaults");
            // The next save would overwrite it: keep the unreadable file
            // beside, where the room and the keys can still be recovered.
            if matches!(e, config::ConfigError::Parse(_)) {
                let path = data_dir.join(config::CONFIG_FILE_NAME);
                let _ = std::fs::rename(&path, path.with_extension("json.bad"));
            }
            AppConfig::default()
        });
        // Credentials still in the config (an older version, or a session
        // without the keyring) move into the vault right away.
        let plain = vault::holds_credentials(&config);
        let mut config = config;
        let vault = Vault::open(&data_dir, &mut config);
        let migrate = plain && matches!(vault, Vault::Ready { .. });
        let manual = Manual::default();
        // One id for this launch, by which the other computers know it both
        // when it claims a bulb and when it shares some.
        let me = uuid::Uuid::new_v4().to_string();
        let host = peers::host_name();
        let state = AppState {
            data_dir,
            config: Mutex::new(config),
            vault: Mutex::new(vault),
            unverified: Mutex::new(Vec::new()),
            cover_challenges: covers::Challenges::default(),
            effects: runner::Effects::default(),
            manual,
            auto_owner: Mutex::new(auto::Owner::default()),
            sleep: sleep::Timer::default(),
            share: share::Table::new(me.clone(), host.clone()),
            leases: Arc::new(Leases::new(me, host, lease::LISTEN)),
            ui_language: Mutex::new("en"),
        };
        if migrate && let Err(e) = state.persist() {
            log::error!("could not move the credentials into the vault: {e}");
        }
        state
    }

    /// The config, locked.
    pub fn lock_config(&self) -> AppResult<MutexGuard<'_, AppConfig>> {
        self.config.lock().map_err(|_| AppError::poisoned())
    }

    /// Persist the current in-memory config to disk.
    pub fn persist(&self) -> AppResult<()> {
        let cfg = self.lock_config()?;
        let on_disk = self
            .vault
            .lock()
            .map_err(|_| AppError::poisoned())?
            .seal(&self.data_dir, &cfg);
        config::save(&self.data_dir, &on_disk).map_err(|e| AppError::new("save_failed").detail(e))
    }

    /// Whether the credentials are sealed on disk this session, rather than
    /// kept in `config.json` for want of a keyring.
    pub fn credentials_sealed(&self) -> bool {
        self.vault.lock().is_ok_and(|v| v.is_sealing())
    }

    /// Does any effect drive some light?
    pub fn is_running(&self) -> bool {
        self.effects.is_running()
    }
}
