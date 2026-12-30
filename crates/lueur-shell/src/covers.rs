//! The curtains, blinds and shutters of the room: finding them, pairing
//! their hubs, moving them and asking where they stand.
//!
//! The families speak through [`lueur_core::cover`]; Tuya's go through
//! `tuya.rs`, whose transport the core leaves to the shell. Nothing here
//! runs by itself: a motor moves when the user asks for it, never because of
//! an effect, a timer or a search.

use crate::error::{AppError, AppResult};
use crate::lights::PowerResult;
use crate::state::AppState;
use crate::tuya;
use lueur_core::config::AppConfig;
use lueur_core::cover::{
    self, Cover, CoverCommand, CoverHub, CoverKind, CoverState, Family, Seen, bond, dirigera,
    motion, somfy, tuya as dps,
};
use lueur_core::device::http::is_cert_mismatch;
use lueur_core::device::{DeviceKind, Pairings, TuyaDevice};
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A DIRIGERA hub forgets a pairing asked for a minute ago: another is asked
/// for before that.
const CHALLENGE_LIFE: Duration = Duration::from_secs(50);

/// The DIRIGERA pairings under way, by hub, kept from one try to the next
/// while the user reaches for the button.
#[derive(Default)]
pub struct Challenges(Mutex<HashMap<String, (Instant, dirigera::Challenge)>>);

/// How often a command goes out again to a Tuya motor that turned the
/// connection down, and how long it waits in between. It takes one at a time,
/// and a search knocks on it too.
const TUYA_TRIES: usize = 3;
const TUYA_GAP: Duration = Duration::from_millis(500);
/// How long a motor is given to let go of a connection just closed.
const TUYA_REST: Duration = Duration::from_millis(100);

/// A Tuya motor takes one connection at a time: asking where it stands and
/// moving it take turns, each motor on its own, so stopping one never waits
/// on another that is off.
static TUYA_TURNS: Mutex<BTreeMap<String, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

/// Talk to the Tuya motor `id` when its turn comes, up to `tries` times.
fn tuya_turn<T>(id: &str, tries: usize, talk: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let turn = {
        let mut turns = TUYA_TURNS.lock().unwrap_or_else(|p| p.into_inner());
        Arc::clone(turns.entry(id.to_string()).or_default())
    };
    let _turn = turn.lock().unwrap_or_else(|p| p.into_inner());
    let mut result = talk();
    for _ in 1..tries {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(TUYA_GAP);
        result = talk();
    }
    // The next one would find the connection still taken.
    std::thread::sleep(TUYA_REST);
    result
}

/// What a search found, for the interface: no credential in it.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// Every cover Lueur can move, those already in the room included.
    pub covers: Vec<Cover>,
    /// Where each stands, by id.
    pub states: BTreeMap<String, CoverState>,
    /// The hubs waiting to be paired.
    pub waiting: Vec<CoverHub>,
}

/// Search the network for covers of every family, and bring those already in
/// the room in line with where they answered.
pub fn discover(state: &AppState, timeout: Duration) -> AppResult<Found> {
    let (pairings, known) = {
        let cfg = state.lock_config()?;
        (cfg.pairings.clone(), cfg.covers.clone())
    };
    let (mut search, tuya) = std::thread::scope(|scope| {
        let tuya = scope.spawn(|| tuya_search(timeout, &pairings, &known));
        let search = cover::discover(timeout, &pairings.covers, &known);
        (search, tuya.join().unwrap_or_default())
    });
    let states = search
        .covers
        .iter()
        .map(|s| (s.cover.id.clone(), s.state))
        .collect();
    let mut covers: Vec<Cover> = search.covers.drain(..).map(|s| s.cover).collect();
    covers.extend(tuya);
    let changed = follow(&mut *state.lock_config()?, &covers, &search.moved);
    if changed {
        state.persist()?;
    }
    Ok(Found {
        covers,
        states,
        waiting: search.waiting,
    })
}

/// Where the imported curtain motors are.
fn tuya_search(timeout: Duration, pairings: &Pairings, known: &[Cover]) -> Vec<Cover> {
    if pairings.tuya_covers.is_empty() {
        return Vec::new();
    }
    // The search only needs an id and a key, whatever the device.
    let devices: Vec<TuyaDevice> = pairings
        .tuya_covers
        .iter()
        .map(|t| TuyaDevice {
            id: t.id.clone(),
            name: t.name.clone(),
            key: t.key.clone(),
            product: t.product.clone(),
            dps: Default::default(),
        })
        .collect();
    let hints = known
        .iter()
        .filter_map(|c| match &c.kind {
            CoverKind::Tuya { version } => Some((
                c.id.strip_prefix(dps::ID_PREFIX)?.to_string(),
                (c.ip.clone(), version.clone()),
            )),
            _ => None,
        })
        .collect();
    tuya::discover(timeout, &devices, &hints)
        .into_iter()
        .filter_map(|d| {
            let own = d.id.strip_prefix(dps::ID_PREFIX)?;
            let motor = pairings.tuya_covers.iter().find(|t| t.id == own)?;
            let DeviceKind::Tuya { version, .. } = d.kind else {
                return None;
            };
            Some(Cover {
                hub: d.id.clone(),
                id: d.id,
                name: d.name,
                model: d.model,
                ip: d.ip,
                port: d.port,
                kind: CoverKind::Tuya { version },
                positionable: motor.dps.target.is_some(),
                favorite: None,
            })
        })
        .collect()
}

/// Bring the covers of the room and the paired hubs in line with where a
/// search reached them. True when something changed.
fn follow(cfg: &mut AppConfig, found: &[Cover], moved: &[CoverHub]) -> bool {
    let mut changed = false;
    for hub in moved {
        // Only the address: what was granted, and the certificate that
        // vouched for the move, stay as paired.
        if let Some(h) = cfg
            .pairings
            .covers
            .iter_mut()
            .find(|h| h.id == hub.id && h.cert == hub.cert && h.credential == hub.credential)
        {
            h.ip.clone_from(&hub.ip);
            h.port = hub.port;
            changed = true;
        }
    }
    for cover in &mut cfg.covers {
        let Some(seen) = found.iter().find(|f| f.id == cover.id) else {
            continue;
        };
        let next = Cover {
            // The name and the favourite are the user's.
            name: cover.name.clone(),
            favorite: cover.favorite,
            // A radio motor that has not said where it is since its bridge
            // started does not lose its positions for that.
            positionable: cover.positionable || seen.positionable,
            ..seen.clone()
        };
        if *cover != next {
            *cover = next;
            changed = true;
        }
    }
    changed
}

/// Pair with the hub `found` by a search. `secret` is the token or key the
/// user typed, for a family that asks for one.
///
/// Fails with `pair_waiting` until the user has pressed the hub's button or
/// plugged it back in; the interface retries.
pub fn pair(state: &AppState, found: &CoverHub, secret: &str) -> AppResult<()> {
    crate::lights::validate_ip(&found.ip)?;
    let secret = secret.trim();
    // The certificate it was paired with holds for as long as some cover
    // here depends on it. With none left the user is starting over, with a
    // hub that was reset or replaced.
    let known = {
        let cfg = state.lock_config()?;
        cfg.pairings
            .covers
            .iter()
            .find(|h| h.id == found.id && cfg.covers.iter().any(|c| c.hub == h.id))
            .cloned()
    };
    let granted = match found.family {
        Family::Somfy => somfy::pair(found, secret, known.as_ref()),
        Family::Motion => motion::pair(found, secret),
        Family::Bond => bond::pair(found),
        Family::Dirigera => press(&state.cover_challenges, found, known.as_ref()),
        Family::Tuya | Family::Shelly | Family::PowerView => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "this family needs no pairing",
        )),
    }
    .map_err(|e| pair_error(found.family, e))?;
    {
        let mut cfg = state.lock_config()?;
        let hubs = &mut cfg.pairings.covers;
        hubs.retain(|h| h.id != granted.id);
        hubs.push(granted);
    }
    state.persist()
}

/// Forget the pairings here whose hub now refuses them, among those `offered`
/// brings another credential for: a token revoked or mistyped would keep the
/// one that works out. A pairing its hub still takes stays, as does one whose
/// hub is off, or shows another certificate than it was paired with.
pub fn forget_refused(state: &AppState, offered: &[CoverHub]) -> AppResult<()> {
    let mine: Vec<CoverHub> = {
        let cfg = state.lock_config()?;
        let paired = cfg.pairings.covers.iter();
        paired
            .filter(|h| {
                offered.iter().any(|o| {
                    o.id == h.id && !o.credential.is_empty() && o.credential != h.credential
                })
            })
            .cloned()
            .collect()
    };
    // Asked with the lock free: a hub can take seconds to answer.
    let refused: Vec<CoverHub> = mine
        .into_iter()
        .filter(|h| {
            cover::read(h).is_err_and(|e| {
                e.kind() == io::ErrorKind::PermissionDenied && !is_cert_mismatch(&e)
            })
        })
        .collect();
    if !refused.is_empty() {
        let mut cfg = state.lock_config()?;
        cfg.pairings.covers.retain(|h| !refused.contains(h));
    }
    Ok(())
}

fn pair_error(family: Family, e: io::Error) -> AppError {
    if e.kind() == io::ErrorKind::WouldBlock {
        AppError::new("pair_waiting").subject(family.id())
    } else if is_cert_mismatch(&e) {
        AppError::new("cover_cert_changed")
    } else if matches!(
        e.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::InvalidData
    ) && family.pairing() == cover::Pairing::Secret
    {
        // What was typed is not echoed, here or in the log.
        AppError::new("cover_secret_refused")
    } else {
        AppError::new("pair_failed").detail(e)
    }
}

/// One try at a DIRIGERA pairing, on the challenge the hub last gave.
fn press(
    challenges: &Challenges,
    found: &CoverHub,
    known: Option<&CoverHub>,
) -> io::Result<CoverHub> {
    let poisoned = || io::Error::other("lock poisoned");
    let held = challenges
        .0
        .lock()
        .map_err(|_| poisoned())?
        .get(&found.id)
        .filter(|(at, _)| at.elapsed() < CHALLENGE_LIFE)
        .map(|(_, c)| c.clone());
    let challenge = match held {
        Some(c) => c,
        None => {
            let c = dirigera::begin(found, known)?;
            challenges
                .0
                .lock()
                .map_err(|_| poisoned())?
                .insert(found.id.clone(), (Instant::now(), c.clone()));
            c
        }
    };
    let result = dirigera::finish(found, &challenge);
    if !matches!(&result, Err(e) if e.kind() == io::ErrorKind::WouldBlock) {
        challenges
            .0
            .lock()
            .map_err(|_| poisoned())?
            .remove(&found.id);
    }
    result
}

/// How a cover is reached: through its hub, or with its Tuya key.
enum Route {
    Hub(CoverHub),
    Tuya {
        id: String,
        key: String,
        dps: dps::CoverDps,
    },
}

fn route(cover: &Cover, pairings: &Pairings) -> Option<Route> {
    match &cover.kind {
        CoverKind::Tuya { .. } => {
            let own = cover.id.strip_prefix(dps::ID_PREFIX)?;
            let motor = pairings
                .tuya_covers
                .iter()
                .find(|t| t.id == own && !t.key.is_empty())?;
            Some(Route::Tuya {
                id: motor.id.clone(),
                key: motor.key.clone(),
                dps: motor.dps,
            })
        }
        _ => CoverHub::of(cover, &pairings.covers).map(Route::Hub),
    }
}

fn version_of(cover: &Cover) -> &str {
    match &cover.kind {
        CoverKind::Tuya { version } => version,
        _ => "",
    }
}

/// Send each cover named its command. One not linked to this computer is left
/// out, unless none of them is: its card says what it waits for, and it is
/// no reason for "close all" to fail each time. The hubs are reached all at once, and
/// one that does not answer leaves the others their turn; the covers that
/// did not move are named in the result.
pub fn send(state: &AppState, moves: &[(String, CoverCommand)]) -> AppResult<PowerResult> {
    let (pairings, moves) = {
        let cfg = state.lock_config()?;
        let moves: Vec<(Cover, CoverCommand)> = moves
            .iter()
            .filter_map(|(id, command)| {
                let cover = cfg.covers.iter().find(|c| c.id == *id)?;
                Some((cover.clone(), *command))
            })
            .collect();
        (cfg.pairings.clone(), moves)
    };
    if moves.is_empty() {
        return Err(AppError::new("no_covers"));
    }
    let (moves, unlinked): (Vec<_>, Vec<_>) = moves
        .into_iter()
        .partition(|(c, _)| route(c, &pairings).is_some());
    if moves.is_empty() {
        let names: Vec<String> = unlinked.into_iter().map(|(c, _)| c.name).collect();
        return Err(AppError::new("cover_unlinked").subject(names.join(", ")));
    }
    let names: Vec<(String, String)> = moves
        .iter()
        .map(|(c, _)| (c.id.clone(), c.name.clone()))
        .collect();
    let failed: Vec<(String, io::Error)> = std::thread::scope(|scope| {
        let calls: Vec<_> = cover::by_hub(moves)
            .into_values()
            .map(|group| {
                let pairings = &pairings;
                scope.spawn(move || send_group(&group, pairings))
            })
            .collect();
        calls
            .into_iter()
            .flat_map(|c| c.join().unwrap_or_default())
            .collect()
    });
    for (id, e) in &failed {
        log::warn!(id = id.as_str(); "a cover did not take its command: {e}");
    }
    let name = |id: &str| {
        names
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, n)| n.clone())
            .unwrap_or_default()
    };
    // Every one refused: pairing again is what mends it, so it is said.
    if failed.len() == names.len()
        && failed
            .iter()
            .all(|(_, e)| e.kind() == io::ErrorKind::PermissionDenied)
        && let Some((id, _)) = failed.first()
    {
        return Err(AppError::new("cover_refused").subject(name(id)));
    }
    Ok(PowerResult {
        total: names.len(),
        succeeded: names.len() - failed.len(),
        failures: failed.iter().map(|(id, _)| name(id)).collect(),
    })
}

fn send_group(group: &[(Cover, CoverCommand)], pairings: &Pairings) -> Vec<(String, io::Error)> {
    let Some((first, _)) = group.first() else {
        return Vec::new();
    };
    match route(first, pairings) {
        Some(Route::Hub(hub)) => cover::send(&hub, group),
        // A Tuya motor is its own hub, so it is alone in its group.
        Some(Route::Tuya { id, key, dps }) => group
            .iter()
            .filter_map(|(c, command)| {
                dps.command(command.for_cover(c))
                    .and_then(|value| {
                        tuya_turn(&id, TUYA_TRIES, || {
                            tuya::write_dps(&id, &key, &c.ip, version_of(c), value.clone())
                        })
                    })
                    .err()
                    .map(|e| (c.id.clone(), e))
            })
            .collect(),
        None => group
            .iter()
            .map(|(c, _)| {
                let e = io::Error::new(io::ErrorKind::PermissionDenied, "its hub is not paired");
                (c.id.clone(), e)
            })
            .collect(),
    }
}

/// What the covers of the room answered.
#[derive(Debug, Clone, Default)]
pub struct Standing {
    /// Where each stands, by id. One that did not answer has no entry.
    pub states: BTreeMap<String, CoverState>,
    /// The ids of those whose hub is not paired with this computer, or whose
    /// Smart Life key it does not have: they came from another computer, or
    /// from a configuration file.
    pub unlinked: Vec<String>,
}

/// Where every cover of the room stands. Asking moves nothing.
pub fn states(state: &AppState) -> AppResult<Standing> {
    let (pairings, covers) = {
        let cfg = state.lock_config()?;
        (cfg.pairings.clone(), cfg.covers.clone())
    };
    let (linked, unlinked): (Vec<Cover>, Vec<Cover>) = covers
        .into_iter()
        .partition(|c| route(c, &pairings).is_some());
    let groups = cover::by_hub(
        linked
            .into_iter()
            .map(|c| (c, CoverCommand::Stop))
            .collect(),
    );
    let states = std::thread::scope(|scope| {
        let calls: Vec<_> = groups
            .into_values()
            .map(|group| {
                let pairings = &pairings;
                scope.spawn(move || read_group(&group, pairings))
            })
            .collect();
        calls
            .into_iter()
            .flat_map(|c| c.join().unwrap_or_default())
            .collect()
    });
    Ok(Standing {
        states,
        unlinked: unlinked.into_iter().map(|c| c.id).collect(),
    })
}

/// Where the covers of one hub stand; the commands grouped with them are
/// ignored.
fn read_group(group: &[(Cover, CoverCommand)], pairings: &Pairings) -> Vec<(String, CoverState)> {
    let Some((first, _)) = group.first() else {
        return Vec::new();
    };
    let answer: io::Result<Vec<(String, CoverState)>> = match route(first, pairings) {
        Some(Route::Hub(hub)) => cover::read(&hub).map(|seen: Vec<Seen>| {
            seen.into_iter()
                .filter(|s| group.iter().any(|(c, _)| c.id == s.cover.id))
                .map(|s| (s.cover.id, s.state))
                .collect()
        }),
        Some(Route::Tuya { id, key, dps }) => tuya_turn(&id, 2, || {
            tuya::read_dps(&id, &key, &first.ip, version_of(first))
        })
        .map(|status| vec![(first.id.clone(), dps.state(&status))]),
        None => Ok(Vec::new()),
    };
    answer.unwrap_or_else(|e| {
        log::debug!(id = first.hub.as_str(); "cannot tell where its covers stand: {e}");
        Vec::new()
    })
}

/// Every address the covers would be reached at.
pub fn addresses(cfg: &AppConfig) -> impl Iterator<Item = &String> {
    cfg.covers
        .iter()
        .map(|c| &c.ip)
        .chain(cfg.pairings.covers.iter().map(|h| &h.ip))
}

/// Keep what a search learnt of the covers in `before`: the interface's copy
/// in `after` may be older, and only its names, its favourites and its order
/// are its own.
pub fn keep_reached(after: &mut [Cover], before: &[Cover]) {
    for cover in after {
        if let Some(b) = before.iter().find(|b| b.id == cover.id) {
            *cover = Cover {
                name: std::mem::take(&mut cover.name),
                favorite: cover.favorite,
                ..b.clone()
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shutter(id: &str, ip: &str) -> Cover {
        Cover {
            id: format!("somfy:{id}"),
            hub: "somfy:2001-1234-5678".into(),
            name: "Salon".into(),
            model: String::new(),
            ip: ip.into(),
            port: 8443,
            kind: CoverKind::Somfy { url: id.into() },
            positionable: true,
            favorite: None,
        }
    }

    fn hub(ip: &str) -> CoverHub {
        CoverHub {
            family: Family::Somfy,
            id: "somfy:2001-1234-5678".into(),
            name: "TaHoma".into(),
            ip: ip.into(),
            port: 8443,
            credential: "somfy-secret".into(),
            cert: "ab".repeat(32),
        }
    }

    fn config() -> AppConfig {
        AppConfig {
            covers: vec![shutter("io://1/2", "192.168.1.2")],
            pairings: Pairings {
                covers: vec![hub("192.168.1.2")],
                ..Pairings::default()
            },
            ..AppConfig::default()
        }
    }

    #[test]
    fn a_hub_that_moved_takes_its_covers_along() {
        let mut cfg = config();
        let mut seen = shutter("io://1/2", "192.168.1.7");
        seen.name = "Renamed in its app".into();
        seen.positionable = false;
        assert!(follow(&mut cfg, &[seen.clone()], &[hub("192.168.1.7")]));
        assert_eq!(cfg.pairings.covers[0].ip, "192.168.1.7");
        assert_eq!(cfg.covers[0].ip, "192.168.1.7");
        assert_eq!(cfg.covers[0].name, "Salon");
        assert!(cfg.covers[0].positionable);
        // Nothing new: nothing to write.
        assert!(!follow(&mut cfg, &[seen], &[]));
        // Another certificate moves nothing.
        let other = CoverHub {
            cert: "cd".repeat(32),
            ..hub("192.168.1.66")
        };
        assert!(!follow(&mut cfg, &[], &[other]));
        assert_eq!(cfg.pairings.covers[0].ip, "192.168.1.7");
    }

    #[test]
    fn a_cover_goes_through_its_pairing_wherever_it_claims_to_be() {
        let cfg = config();
        // The address in the cover is a copy anyone could have edited.
        let forged = shutter("io://1/2", "192.168.1.66");
        let Some(Route::Hub(h)) = route(&forged, &cfg.pairings) else {
            panic!("no route");
        };
        assert_eq!(h.ip, "192.168.1.2");
        assert!(route(&forged, &Pairings::default()).is_none());
    }

    #[test]
    fn the_interface_only_renames_covers() {
        let before = [shutter("io://1/2", "192.168.1.7")];
        let mut after = [Cover {
            name: "Chambre".into(),
            ..shutter("io://1/2", "192.168.1.2")
        }];
        keep_reached(&mut after, &before);
        assert_eq!(after[0].name, "Chambre");
        assert_eq!(after[0].ip, "192.168.1.7");
    }

    #[test]
    fn a_refused_token_is_told_apart_from_a_silent_hub() {
        let e = |kind| pair_error(Family::Somfy, io::Error::from(kind)).code;
        assert_eq!(e(io::ErrorKind::PermissionDenied), "cover_secret_refused");
        assert_eq!(e(io::ErrorKind::InvalidData), "cover_secret_refused");
        assert_eq!(e(io::ErrorKind::TimedOut), "pair_failed");
        assert_eq!(
            pair_error(Family::Bond, io::Error::from(io::ErrorKind::WouldBlock)).code,
            "pair_waiting"
        );
    }

    #[test]
    fn every_address_is_checked() {
        let cfg = config();
        assert_eq!(addresses(&cfg).count(), 2);
        assert!(addresses(&cfg).all(|ip| crate::lights::validate_ip(ip).is_ok()));
    }
}
