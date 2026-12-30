//! Motorised curtains, blinds and shutters, of every family Lueur can move.
//!
//! Daylight is part of a room's lighting, so the window moves what lets it
//! in. Every family here is driven on the local network: straight to the
//! motor (Shelly), or through the hub its maker sells (Somfy TaHoma, IKEA
//! DIRIGERA, PowerView, Motion Blinds, Bond). Tuya's transport lives in the
//! shell, as it does for the bulbs; [`tuya`] only says what to write.
//!
//! Two rules hold for all of them:
//!
//! * A motor only ever moves because the user asked for it, by a button or
//!   by bringing back a scene. No effect, timer or automatic mode does.
//! * A garage door, a gate, a window or an awning is never listed, so
//!   "close all" cannot move one.
//!
//! A position is a percentage of opening: 100 is fully open, 0 fully
//! closed. Families that count the other way round are turned over in their
//! own module.

pub mod bond;
pub mod dirigera;
pub mod motion;
pub mod powerview;
pub mod shelly;
pub mod somfy;
pub mod tuya;

use crate::device::Masked;
use crate::device::common;
use crate::device::http::{self, Response, Trust};
use crate::device::hue::parse_pin;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::time::Duration;

/// How long a hub may take to answer. A motor's hub is slower than a bulb,
/// and nothing here runs per frame.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(4);

/// The most covers one hub lists. A house has far fewer; what a hub claims
/// beyond that is dropped.
const MAX_PER_HUB: usize = 128;

/// Who makes the motor or its hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Somfy,
    Tuya,
    Shelly,
    Dirigera,
    PowerView,
    Motion,
    Bond,
}

/// What a hub wants before it takes commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pairing {
    /// Nothing.
    Open,
    /// A token or key the user copies from the maker's app.
    Secret,
    /// A press on its button.
    Button,
    /// To be unplugged and plugged back in.
    PowerCycle,
}

impl Family {
    pub fn id(self) -> &'static str {
        match self {
            Family::Somfy => "somfy",
            Family::Tuya => "tuya",
            Family::Shelly => "shelly",
            Family::Dirigera => "dirigera",
            Family::PowerView => "powerview",
            Family::Motion => "motion",
            Family::Bond => "bond",
        }
    }

    pub fn pairing(self) -> Pairing {
        match self {
            Family::Somfy | Family::Motion => Pairing::Secret,
            Family::Dirigera => Pairing::Button,
            Family::Bond => Pairing::PowerCycle,
            // Tuya's keys come with the Smart Life import.
            Family::Tuya | Family::Shelly | Family::PowerView => Pairing::Open,
        }
    }
}

/// What is needed to reach one cover, beyond its address. No credential is
/// ever in here: those stay with the hub's pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "family", rename_all = "lowercase")]
pub enum CoverKind {
    /// Its `deviceURL` on the TaHoma box.
    Somfy { url: String },
    /// The protocol version its Wi-Fi module speaks, once found.
    Tuya {
        #[serde(default)]
        version: String,
    },
    /// The channel of the relay, and the generation of its API.
    Shelly { channel: u8, generation: u8 },
    /// Its id on the DIRIGERA hub.
    Dirigera { device: String },
    /// Its id and shape on a PowerView hub, and the hub's generation.
    PowerView {
        shade: u32,
        shape: u32,
        generation: u8,
    },
    /// Its address behind a Motion Blinds bridge, and the type to name with
    /// it.
    Motion { mac: String, device_type: String },
    /// Its id on the Bond bridge.
    Bond { device: String },
}

impl CoverKind {
    pub fn family(&self) -> Family {
        match self {
            CoverKind::Somfy { .. } => Family::Somfy,
            CoverKind::Tuya { .. } => Family::Tuya,
            CoverKind::Shelly { .. } => Family::Shelly,
            CoverKind::Dirigera { .. } => Family::Dirigera,
            CoverKind::PowerView { .. } => Family::PowerView,
            CoverKind::Motion { .. } => Family::Motion,
            CoverKind::Bond { .. } => Family::Bond,
        }
    }
}

/// One motorised curtain, blind or shutter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cover {
    /// Stable across address changes, and prefixed by its family.
    pub id: String,
    /// The hub it sits behind, or the device itself when it has none.
    pub hub: String,
    /// What the user calls it: the name its own app knows until renamed
    /// here, and empty when it has none.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub model: String,
    pub ip: String,
    pub port: u16,
    pub kind: CoverKind,
    /// Whether it can stop at a given position, rather than only open and
    /// close.
    #[serde(default)]
    pub positionable: bool,
    /// The favourite position the user gave it here, as a percentage of
    /// opening. The user's, like the name. A motor that keeps a favourite of
    /// its own, as Somfy's My, has it in its state instead (see [`Preset`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite: Option<u8>,
}

/// What a cover is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverCommand {
    Open,
    Close,
    Stop,
    /// Go to this percentage of opening.
    Position(u8),
    /// Go to the favourite position the motor keeps itself.
    Favorite,
    /// Make this percentage of opening the favourite the motor keeps, where
    /// its [`Preset`] can be set. It moves nothing.
    KeepFavorite(u8),
}

impl CoverCommand {
    /// The command `cover` can carry out for this one: a motor that takes no
    /// position goes to the nearer end.
    pub fn for_cover(self, cover: &Cover) -> Self {
        match self {
            CoverCommand::Position(p) if !cover.positionable => {
                if p >= 50 {
                    CoverCommand::Open
                } else {
                    CoverCommand::Close
                }
            }
            CoverCommand::Position(p) => CoverCommand::Position(p.min(100)),
            CoverCommand::KeepFavorite(p) => CoverCommand::KeepFavorite(p.min(100)),
            other => other,
        }
    }
}

/// A favourite position kept by the motor itself, which its own remote
/// brings back too: Somfy's My, Bond's Preset, the third limit of a Motion
/// Blinds motor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Preset {
    /// Where it is, as a percentage of opening, when the hub says.
    pub position: Option<u8>,
    /// Whether [`CoverCommand::KeepFavorite`] can change it.
    pub settable: bool,
}

/// Where a cover stands, as far as its hub knows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CoverState {
    /// Percentage of opening. `None` when the motor never says (a one-way
    /// radio).
    pub position: Option<u8>,
    pub moving: bool,
    /// The favourite its motor keeps, if it keeps one.
    pub preset: Option<Preset>,
}

/// A cover and where it stands, as its hub lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub cover: Cover,
    pub state: CoverState,
}

/// A hub Lueur can talk to: its address, and what it granted. Kept among the
/// pairings for the families that need one.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverHub {
    pub family: Family,
    /// The hub's own id, prefixed by its family.
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub ip: String,
    pub port: u16,
    /// The token or key it granted, empty for a family without one.
    #[serde(default)]
    pub credential: String,
    /// Its pinned certificate's SHA-256 in hex, for a hub that speaks TLS.
    #[serde(default)]
    pub cert: String,
}

impl fmt::Debug for CoverHub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CoverHub")
            .field("family", &self.family)
            .field("id", &self.id)
            .field("name", &self.name)
            .field("ip", &self.ip)
            .field("port", &self.port)
            .field("credential", &Masked(&self.credential))
            .field("cert", &self.cert)
            .finish()
    }
}

impl CoverHub {
    /// A hub as heard on the network, with nothing granted yet.
    fn heard(family: Family, id: String, name: String, ip: String, port: u16) -> Self {
        CoverHub {
            family,
            id,
            name,
            ip,
            port,
            credential: String::new(),
            cert: String::new(),
        }
    }

    /// The hub to reach `cover` through: its pairing, or the address the
    /// cover itself carries for a family that needs none. `None` when the
    /// pairing it needs is missing.
    pub fn of(cover: &Cover, paired: &[CoverHub]) -> Option<CoverHub> {
        let family = cover.kind.family();
        if family.pairing() == Pairing::Open {
            return Some(CoverHub::heard(
                family,
                cover.hub.clone(),
                String::new(),
                cover.ip.clone(),
                cover.port,
            ));
        }
        paired
            .iter()
            .find(|h| h.family == family && h.id == cover.hub && !h.credential.is_empty())
            .cloned()
    }

    /// Whether this hub proves who it is wherever it answers: its pinned
    /// certificate does, and a Motion Blinds key never leaves this computer.
    fn follows(&self) -> bool {
        !self.cert.is_empty() || self.family == Family::Motion
    }

    /// One request to a hub that speaks TLS, to the certificate it was
    /// paired with and to nothing else.
    fn pinned(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        accept: &[u16],
    ) -> io::Result<Response> {
        let pin = parse_pin(&self.cert).ok_or_else(|| invalid("no pinned certificate"))?;
        let bearer = format!("Bearer {}", safe(&self.credential)?);
        let response = http::request_headed(
            Trust::Pinned(pin),
            method,
            &self.ip,
            self.port,
            path,
            body.map(Value::to_string).as_deref(),
            &[("Authorization", &bearer)],
            TIMEOUT,
        )?;
        checked(response, accept)
    }

    /// One request in the clear, to a hub that takes no credential.
    fn clear(&self, method: &str, path: &str, body: Option<&Value>) -> io::Result<Response> {
        let response = http::request(
            method,
            &self.ip,
            self.port,
            path,
            body.map(Value::to_string).as_deref(),
            TIMEOUT,
        )?;
        checked(response, &[])
    }
}

/// What a search found.
#[derive(Debug, Clone, Default)]
pub struct Search {
    /// The covers Lueur can move, and where they stand.
    pub covers: Vec<Seen>,
    /// The hubs that wait to be paired.
    pub waiting: Vec<CoverHub>,
    /// The paired hubs that answered at a new address, and proved it was
    /// them.
    pub moved: Vec<CoverHub>,
}

/// Search every family but Tuya at once. `paired` are the hubs Lueur holds a
/// credential for, and `known` the covers already in the room: both are also
/// looked for where they last were, for a network that filters mDNS.
pub fn discover(timeout: Duration, paired: &[CoverHub], known: &[Cover]) -> Search {
    type Browse = fn(Duration) -> io::Result<Vec<CoverHub>>;
    let families: [(Family, Browse); 6] = [
        (Family::Somfy, somfy::browse),
        (Family::Shelly, shelly::browse),
        (Family::Dirigera, dirigera::browse),
        (Family::PowerView, powerview::browse),
        (Family::Motion, motion::browse),
        (Family::Bond, bond::browse),
    ];
    std::thread::scope(|scope| {
        let searches: Vec<_> = families
            .into_iter()
            .map(|(family, browse)| {
                scope.spawn(move || {
                    let heard = browse(timeout).unwrap_or_else(|e| {
                        log::warn!(family = family.id(); "cover search failed: {e}");
                        Vec::new()
                    });
                    visit(targets(family, heard, paired, known))
                })
            })
            .collect();
        let mut all = Search::default();
        for search in searches {
            if let Ok(found) = search.join() {
                all.covers.extend(found.covers);
                all.waiting.extend(found.waiting);
                all.moved.extend(found.moved);
            }
        }
        all.covers.sort_by(|a, b| a.cover.id.cmp(&b.cover.id));
        all.covers.dedup_by(|a, b| a.cover.id == b.cover.id);
        all.waiting.sort_by(|a, b| a.id.cmp(&b.id));
        all.waiting.dedup_by(|a, b| a.id == b.id);
        log::debug!(
            "cover search found {}, {} to pair",
            all.covers.len(),
            all.waiting.len()
        );
        all
    })
}

/// A hub to visit after a search, and whether its pairing is for another
/// address than the one it is tried at.
#[derive(Debug, PartialEq, Eq)]
struct Target {
    hub: CoverHub,
    moved: bool,
}

/// Which hubs to ask for their covers, and with what: a credential goes to
/// the address it was granted at, or to a new one only where the hub proves
/// itself (see [`CoverHub::follows`]). Any other hub is listed without one.
fn targets(
    family: Family,
    heard: Vec<CoverHub>,
    paired: &[CoverHub],
    known: &[Cover],
) -> Vec<Target> {
    let mut out: Vec<Target> = Vec::new();
    let mut add = |hub: CoverHub, moved: bool| {
        // A hub without a pairing is known by its address until it is read.
        let same = |t: &Target| {
            t.hub.ip == hub.ip && (t.hub.id == hub.id || family.pairing() == Pairing::Open)
        };
        if !out.iter().any(same) {
            out.push(Target { hub, moved });
        }
    };
    let mine = |h: &&CoverHub| h.family == family;
    // Where they last were first: a hub that still answers there is not
    // looked for elsewhere.
    paired
        .iter()
        .filter(mine)
        .filter(|h| !h.credential.is_empty())
        .for_each(|h| add(h.clone(), false));
    if family.pairing() == Pairing::Open {
        known
            .iter()
            .filter(|c| c.kind.family() == family)
            .filter_map(|c| CoverHub::of(c, &[]))
            .for_each(|h| add(h, false));
    }
    for hub in heard {
        if common::ipv4(&hub.ip).is_err() {
            continue;
        }
        let pairing = paired
            .iter()
            .filter(mine)
            .find(|p| p.id == hub.id && !p.credential.is_empty());
        match pairing {
            Some(p) if p.ip == hub.ip => {}
            Some(p) if p.follows() => add(
                CoverHub {
                    ip: hub.ip,
                    port: hub.port,
                    ..p.clone()
                },
                true,
            ),
            _ => add(hub, false),
        }
    }
    out
}

/// Ask every target for its covers, each on its own thread: a hub that is
/// off keeps the others waiting no longer than itself.
fn visit(targets: Vec<Target>) -> Search {
    let answers: Vec<(Target, io::Result<Vec<Seen>>)> = std::thread::scope(|scope| {
        let asks: Vec<_> = targets
            .into_iter()
            .map(|t| {
                scope.spawn(move || {
                    let unpaired =
                        t.hub.family.pairing() != Pairing::Open && t.hub.credential.is_empty();
                    let answer = if unpaired {
                        Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "not paired",
                        ))
                    } else {
                        read(&t.hub)
                    };
                    (t, answer)
                })
            })
            .collect();
        asks.into_iter().filter_map(|a| a.join().ok()).collect()
    });
    let mut out = Search::default();
    let mut reached: Vec<String> = Vec::new();
    let mut refused: Vec<CoverHub> = Vec::new();
    for (target, answer) in answers {
        match answer {
            Ok(covers) => {
                // The paired address comes first and wins.
                if reached.contains(&target.hub.id) && target.moved {
                    continue;
                }
                reached.push(target.hub.id.clone());
                out.covers.extend(covers);
                if target.moved {
                    out.moved.push(target.hub);
                }
            }
            // Never paired, or its token was revoked: it can be paired.
            Err(e)
                if e.kind() == io::ErrorKind::PermissionDenied
                    && target.hub.family.pairing() != Pairing::Open =>
            {
                refused.push(target.hub);
            }
            Err(e) => {
                log::debug!(
                    family = target.hub.family.id(), id = target.hub.id.as_str();
                    "a cover hub did not answer: {e}"
                );
            }
        }
    }
    // One that answers at its paired address is not offered elsewhere: the
    // other host only claims its id.
    refused.retain(|h| !reached.contains(&h.id));
    out.waiting = refused
        .into_iter()
        .map(|h| CoverHub {
            credential: String::new(),
            cert: String::new(),
            ..h
        })
        .collect();
    out
}

/// The covers behind `hub`, and where each stands.
pub fn read(hub: &CoverHub) -> io::Result<Vec<Seen>> {
    common::ipv4(&hub.ip)?;
    let mut seen = match hub.family {
        Family::Somfy => somfy::read(hub),
        Family::Shelly => shelly::read(hub),
        Family::Dirigera => dirigera::read(hub),
        Family::PowerView => powerview::read(hub),
        Family::Motion => motion::read(hub),
        Family::Bond => bond::read(hub),
        Family::Tuya => Err(shell_only()),
    }?;
    seen.truncate(MAX_PER_HUB);
    Ok(seen)
}

/// Send each cover of `hub` its command. Returns the id of every cover it
/// did not reach, with why; the others were still asked.
pub fn send(hub: &CoverHub, moves: &[(Cover, CoverCommand)]) -> Vec<(String, io::Error)> {
    let moves: Vec<(&Cover, CoverCommand)> =
        moves.iter().map(|(c, m)| (c, m.for_cover(c))).collect();
    let one: fn(&CoverHub, &Cover, CoverCommand) -> io::Result<()> = match hub.family {
        // The box runs one scenario with every shutter in it, so they start
        // together.
        Family::Somfy => return together(&moves, somfy::send(hub, &moves)),
        Family::Tuya => return together(&moves, Err(shell_only())),
        Family::Motion => motion::send,
        Family::Shelly => shelly::send,
        Family::Dirigera => dirigera::send,
        Family::PowerView => powerview::send,
        Family::Bond => bond::send,
    };
    moves
        .iter()
        .filter_map(|(c, m)| one(hub, c, *m).err().map(|e| (c.id.clone(), e)))
        .collect()
}

/// One answer for all of `moves`: when it is an error, none was reached.
fn together(moves: &[(&Cover, CoverCommand)], result: io::Result<()>) -> Vec<(String, io::Error)> {
    let Err(e) = result else {
        return Vec::new();
    };
    moves
        .iter()
        .map(|(c, _)| (c.id.clone(), io::Error::new(e.kind(), e.to_string())))
        .collect()
}

/// Tuya's transport lives in the shell, which handles these itself.
fn shell_only() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "Tuya covers are driven by the shell",
    )
}

/// A paired hub that shows another certificate than the one it was paired
/// with: a hub replaced or reset, or another host in its place.
fn changed() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, http::CertMismatch)
}

/// A favourite asked of a family whose motors keep none.
fn no_preset() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "this motor keeps no favourite position",
    )
}

fn invalid(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// The response, once its status says the request went through. A refused
/// credential is told apart, since pairing again mends it; `accept` are
/// statuses the caller reads itself.
fn checked(response: Response, accept: &[u16]) -> io::Result<Response> {
    if response.ok() || accept.contains(&response.status) {
        return Ok(response);
    }
    Err(match response.status {
        401 | 403 => io::Error::new(io::ErrorKind::PermissionDenied, "the hub refused"),
        status => io::Error::other(format!("the hub answered {status}")),
    })
}

fn json(response: &Response) -> io::Result<Value> {
    serde_json::from_str(&response.body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// A credential or an id fit to go into a header or a path: nothing that
/// could break out of either.
fn safe(s: &str) -> io::Result<&str> {
    let ok = |b: u8| b.is_ascii_alphanumeric() || b"-_.~+=:".contains(&b);
    if !s.is_empty() && s.len() <= 4096 && s.bytes().all(ok) {
        Ok(s)
    } else {
        Err(invalid("an id or a key holds unexpected characters"))
    }
}

/// `v[key]` as text, trimmed, or nothing.
fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect()
}

/// A percentage read from a number of any kind.
fn percent(v: &Value) -> Option<u8> {
    let n = v
        .as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))?;
    (n.is_finite() && (0.0..=100.0).contains(&n)).then(|| n.round() as u8)
}

/// Turn a percentage of closing into one of opening, and back.
fn flip(percent: u8) -> u8 {
    100 - percent.min(100)
}

/// The `covers` of one hub grouped with their commands, so each hub is
/// reached once.
pub fn by_hub(
    moves: Vec<(Cover, CoverCommand)>,
) -> BTreeMap<(Family, String), Vec<(Cover, CoverCommand)>> {
    let mut out: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (cover, command) in moves {
        out.entry((cover.kind.family(), cover.hub.clone()))
            .or_default()
            .push((cover, command));
    }
    out
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The bytes of a base64 text, padded or not. `None` for anything else.
fn from_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut held) = (0u32, 0u32);
    for b in s.trim().trim_end_matches('=').bytes() {
        let v = BASE64.iter().position(|&c| c == b)? as u32;
        bits = (bits << 6 | v) & 0xFFFF;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    Some(out)
}

/// `bytes` in the base64 that fits a URL, without padding.
fn to_base64url(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(match BASE64[(n >> (18 - 6 * i) & 63) as usize] {
                b'+' => '-',
                b'/' => '_',
                c => c as char,
            });
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn hub(family: Family, id: &str, ip: &str) -> CoverHub {
        CoverHub::heard(family, id.into(), String::new(), ip.into(), 80)
    }

    pub(crate) fn cover(kind: CoverKind, positionable: bool) -> Cover {
        Cover {
            id: "x".into(),
            hub: "h".into(),
            name: "Salon".into(),
            model: String::new(),
            ip: "192.168.1.9".into(),
            port: 80,
            kind,
            positionable,
            favorite: None,
        }
    }

    fn paired(family: Family, id: &str, ip: &str, cert: &str) -> CoverHub {
        CoverHub {
            credential: "secret".into(),
            cert: cert.into(),
            ..hub(family, id, ip)
        }
    }

    #[test]
    fn base64_reads_and_writes() {
        assert_eq!(from_base64("U2Fsb24=").unwrap(), b"Salon");
        assert_eq!(from_base64("U2Fsb24").unwrap(), b"Salon");
        assert_eq!(from_base64("w6l0w6k=").unwrap(), "été".as_bytes());
        assert!(from_base64("pas du base64").is_none());
        assert_eq!(to_base64url(b"Salon"), "U2Fsb24");
        assert_eq!(to_base64url(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(to_base64url(&[0; 32]).len(), 43);
    }

    #[test]
    fn a_motor_without_positions_goes_to_the_nearer_end() {
        let plain = cover(CoverKind::Bond { device: "a".into() }, false);
        let fine = Cover {
            positionable: true,
            ..plain.clone()
        };
        let at = CoverCommand::Position;
        assert_eq!(at(30).for_cover(&plain), CoverCommand::Close);
        assert_eq!(at(50).for_cover(&plain), CoverCommand::Open);
        assert_eq!(at(30).for_cover(&fine), at(30));
        assert_eq!(at(130).for_cover(&fine), at(100));
        assert_eq!(CoverCommand::Stop.for_cover(&plain), CoverCommand::Stop);
    }

    #[test]
    fn a_credential_only_follows_a_hub_that_proves_itself() {
        let cert = "ab".repeat(32);
        // Pinned: tried at the new address, with its credential.
        let somfy = [paired(Family::Somfy, "somfy:1", "192.168.1.2", &cert)];
        let found = targets(
            Family::Somfy,
            vec![hub(Family::Somfy, "somfy:1", "192.168.1.7")],
            &somfy,
            &[],
        );
        assert_eq!(found.len(), 2);
        assert!(!found[0].moved);
        assert!(found[1].moved);
        assert_eq!(found[1].hub.ip, "192.168.1.7");
        assert_eq!(found[1].hub.credential, "secret");
        // In the clear: the host claiming its id gets nothing.
        let bond = [paired(Family::Bond, "bond:1", "192.168.1.2", "")];
        let found = targets(
            Family::Bond,
            vec![hub(Family::Bond, "bond:1", "192.168.1.7")],
            &bond,
            &[],
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].hub.credential, "");
        assert!(!found[1].moved);
    }

    #[test]
    fn hubs_outside_the_lan_are_not_visited() {
        let found = targets(
            Family::Shelly,
            vec![
                hub(Family::Shelly, "shelly:1", "8.8.8.8"),
                hub(Family::Shelly, "shelly:2", "example.org"),
            ],
            &[],
            &[],
        );
        assert!(found.is_empty());
    }

    #[test]
    fn a_cover_needs_its_pairing_only_where_there_is_one() {
        let somfy = cover(
            CoverKind::Somfy {
                url: "io://1/2".into(),
            },
            true,
        );
        assert!(CoverHub::of(&somfy, &[]).is_none());
        let pairing = paired(Family::Somfy, "h", "192.168.1.2", "");
        assert_eq!(
            CoverHub::of(&somfy, std::slice::from_ref(&pairing)),
            Some(pairing)
        );
        let shelly = cover(
            CoverKind::Shelly {
                channel: 0,
                generation: 2,
            },
            true,
        );
        assert_eq!(CoverHub::of(&shelly, &[]).unwrap().ip, "192.168.1.9");
    }

    #[test]
    fn a_hub_never_prints_its_credential() {
        let shown = format!("{:?}", paired(Family::Bond, "bond:1", "192.168.1.2", ""));
        assert!(!shown.contains("secret"), "{shown}");
    }

    #[test]
    fn covers_round_trip_through_the_config() {
        let c = cover(
            CoverKind::PowerView {
                shade: 7,
                shape: 1,
                generation: 3,
            },
            true,
        );
        let text = serde_json::to_string(&c).unwrap();
        assert!(text.contains(r#""family":"powerview""#), "{text}");
        assert_eq!(serde_json::from_str::<Cover>(&text).unwrap(), c);
    }

    #[test]
    fn percentages_are_checked() {
        assert_eq!(percent(&serde_json::json!(49.6)), Some(50));
        assert_eq!(percent(&serde_json::json!("12")), Some(12));
        assert_eq!(percent(&serde_json::json!(101)), None);
        assert_eq!(percent(&serde_json::json!(null)), None);
        assert_eq!(flip(30), 70);
    }

    #[test]
    fn commands_are_grouped_by_hub() {
        let a = cover(CoverKind::Bond { device: "a".into() }, false);
        let b = Cover {
            id: "y".into(),
            ..a.clone()
        };
        let c = Cover {
            hub: "other".into(),
            ..a.clone()
        };
        let groups = by_hub(vec![
            (a, CoverCommand::Open),
            (b, CoverCommand::Open),
            (c, CoverCommand::Open),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[&(Family::Bond, "h".to_string())].len(), 2);
    }
}
