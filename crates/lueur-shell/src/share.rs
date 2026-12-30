//! Sending one's bulbs and curtains to another computer running Lueur on the network.
//!
//! The one who receives makes this computer visible for a while; the others
//! see it in their list and may offer it theirs; it accepts or refuses the
//! offer as a whole. Only the bulbs and the curtains travel, by name, without
//! where they stand in the room: the layout stays each computer's own. What
//! they need to be driven goes with them, sealed for the computer that
//! receives (`share_keys.rs`), so nothing has to be paired again there.
//!
//! Everything goes over the port the instances already talk on
//! (`peers::PORT`), as small JSON datagrams of their own kind: no other port
//! is opened, so no firewall asks anything more. A share message carries a
//! `share` field and never a `lueur` one, and an announcement the reverse,
//! so neither is ever read as the other.
//!
//! - A visible computer broadcasts `Visible` every second, and `Hidden` once
//!   when it stops being visible. The others list it until it says so, or
//!   until they have not heard it for `lease::EXPIRY`.
//! - An `Offer` goes to the address the receiver's `Visible` came from, again
//!   every second until an `Answer` comes back, for a minute at most. The
//!   receiver answers every copy of an offer it already decided on, so an
//!   answer lost on the way is sent again.
//!
//! Nothing here is authenticated, as with the leases: anything on the network
//! can say it is visible, or offer bulbs. So an offer is only taken while the
//! user made this computer visible, from a private or link-local address,
//! with bulbs and curtains at private or link-local addresses only, at most
//! [`MAX_BULBS`] and [`MAX_COVERS`] of them, their names cleaned, and whatever credential it
//! carries outside the seal blanked on arrival. The credentials sealed with it
//! are only kept for what it holds, at private addresses, once accepted, and
//! never in place of a pairing made here. The worst a forged offer can do is add
//! what the user accepted to see, which they can remove.

use crate::Shell;
use crate::error::{AppError, AppResult};
use crate::share_keys::{self, KeyPair};
use crate::state::AppState;
use crate::{covers, secrets, service};
use lueur_core::config::AppConfig;
use lueur_core::cover::{Cover, CoverKind};
use lueur_core::device::common::is_lan;
use lueur_core::device::lease::{self, clean_host, clean_text};
use lueur_core::device::{DeviceKind, Pairings};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a computer stays visible once the user makes it so.
pub const VISIBLE_FOR: Duration = Duration::from_secs(10 * 60);
/// The largest share message read or sent, under what one datagram can hold.
/// An offer of [`MAX_BULBS`] bulbs with ordinary names takes about a quarter
/// of it, and their credentials as much.
pub const MAX_DATAGRAM: usize = 60 * 1024;
/// The largest a Lueur from before the credentials reads.
const MAX_DATAGRAM_BEFORE: usize = 32 * 1024;
/// The most bulbs one offer may carry.
pub const MAX_BULBS: usize = 64;
/// The most curtains one offer may carry. With as many bulbs as it may,
/// the whole still fits in one message.
pub const MAX_COVERS: usize = 32;

/// The version of the share messages.
const PROTOCOL: u32 = 1;
/// The longest light name kept, in characters, as the window allows.
const MAX_NAME: usize = 60;
/// The longest model kept, in characters.
const MAX_MODEL: usize = 64;
/// The longest instance or offer id read, in bytes.
const MAX_ID: usize = 64;
/// The longest device id read, in bytes, as the leases allow.
const MAX_DEVICE: usize = 128;
/// The most computers listed as visible at once.
const MAX_VISIBLE: usize = 32;
/// The most offers waiting for an answer here at once.
const MAX_OFFERS: usize = 8;
/// The most offers sent from here whose fate is kept.
const MAX_SENT: usize = 32;
/// The most offers decided here that are kept, to answer their copies again.
const MAX_DECIDED: usize = 32;
/// The most answers waiting to go out at once.
const MAX_ANSWERS: usize = 32;
/// How long an offer waits here for the user's answer.
const OFFER_LIFE: Duration = Duration::from_secs(2 * 60);
/// How long an offer sent from here waits for an answer.
const GIVE_UP: Duration = Duration::from_secs(60);

/// A bulb as it travels: its device, its address and the name of the light
/// it lights on the sender's side. `kind` never carries a credential: those
/// travel apart, sealed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedBulb {
    pub device_id: String,
    pub ip: String,
    pub port: u16,
    pub model: String,
    pub name: String,
    pub kind: DeviceKind,
}

/// What travels from one computer to the other: its bulbs, and its curtains
/// as they are kept in the configuration, which holds no credential.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gift {
    pub bulbs: Vec<SharedBulb>,
    pub covers: Vec<Cover>,
}

impl Gift {
    pub fn is_empty(&self) -> bool {
        self.bulbs.is_empty() && self.covers.is_empty()
    }
}

/// Another computer visible on the network, ready to receive bulbs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visible {
    /// Its instance, to send to.
    pub id: String,
    /// Its computer's name, to show.
    pub host: String,
    /// The code its own screen shows, to tell it from one that took its
    /// name. Empty for an older Lueur, which is sent no credentials.
    pub code: String,
}

/// What another computer offers this one, waiting for the user's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// The offer, to answer it.
    pub id: String,
    /// The sender's computer name.
    pub host: String,
    pub gift: Gift,
    /// The ids of the bulbs and curtains whose credentials came along: they
    /// work here once accepted, with nothing to pair.
    pub opened: Vec<String>,
}

/// Where an offer this computer sent stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// Gone out, no answer yet.
    Waiting,
    Accepted,
    Refused,
    /// Nobody answered in time (the other closed Lueur, or left the network).
    Unanswered,
}

/// What the Share page shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShareStatus {
    /// This computer's name, as the others see it.
    pub host: String,
    /// The code the others see beside it, while it is visible.
    pub code: String,
    /// How long this computer stays visible, if it is.
    pub visible_left: Option<Duration>,
    /// The other computers visible now, by name.
    pub visible: Vec<Visible>,
    /// Offers waiting for an answer here, oldest first.
    pub offers: Vec<Offer>,
    /// The last offer sent from here, per receiving instance id.
    pub sent: Vec<(String, Sent)>,
}

/// Make this computer visible for [`VISIBLE_FOR`], or hidden at once.
pub fn set_visible(state: &AppState, on: bool) -> AppResult<()> {
    state.share.lock().set_visible(on, Instant::now());
    Ok(())
}

/// What the Share page shows now.
pub fn status(state: &AppState) -> ShareStatus {
    state.share.lock().status(Instant::now())
}

/// What this computer would send: every light of the room with a bulb, by the
/// light's name, and every curtain, without credentials.
pub fn to_send(state: &AppState) -> AppResult<Gift> {
    let cfg = state.lock_config()?;
    Ok(Gift {
        bulbs: bulbs_of(&cfg),
        covers: covers_of(&cfg),
    })
}

/// Offer this computer's bulbs and curtains, with what they need to be
/// driven, to the visible instance `to`, which showed `code`.
pub fn send(shell: &Shell, to: &str, code: &str) -> AppResult<()> {
    let gift = to_send(shell)?;
    let pairings = share_keys::of_gift(shell.lock_config()?.pairings.clone(), &gift);
    let id = uuid::Uuid::new_v4().to_string();
    let mut share = shell.share.lock();
    share.send(to, code, gift, &pairings, id, Instant::now())
}

/// Answer the offer `id`. Accepted, what it holds comes back for the window to
/// add to the room (see the Share page), its credentials already among the
/// pairings here; refused, nothing does.
pub fn answer(shell: &Shell, id: &str, accept: bool) -> AppResult<Gift> {
    let (gift, pairings) = shell.share.lock().answer(id, accept, Instant::now())?;
    if pairings != Pairings::default() {
        covers::forget_refused(shell, &pairings.covers)?;
        secrets::merge_pairings(&mut shell.lock_config()?.pairings, pairings);
        service::applied(shell)?;
    }
    Ok(gift)
}

/// The bulbs of `cfg` as they would travel. A light without a bulb is left
/// out, and so is a bulb the receiver would refuse (an address outside the
/// network, a device id too long), so one odd bulb does not cost the rest.
fn bulbs_of(cfg: &AppConfig) -> Vec<SharedBulb> {
    let mut out: Vec<SharedBulb> = Vec::new();
    for light in &cfg.room.lights {
        let Some(b) = cfg.bindings.iter().find(|b| b.light_id == light.id) else {
            continue;
        };
        if out.iter().any(|x| x.device_id == b.device_id) {
            continue;
        }
        let name = if light.name.trim().is_empty() {
            &b.name
        } else {
            &light.name
        };
        let bulb = SharedBulb {
            device_id: b.device_id.clone(),
            ip: b.ip.clone(),
            port: b.port,
            model: b.model.clone(),
            name: name.clone(),
            kind: b.kind.clone(),
        };
        out.extend(clean_bulb(bulb));
        if out.len() == MAX_BULBS {
            break;
        }
    }
    out
}

/// The curtains of `cfg` as they would travel, but for those the receiver
/// would refuse.
fn covers_of(cfg: &AppConfig) -> Vec<Cover> {
    cfg.covers
        .iter()
        .cloned()
        .filter_map(clean_cover)
        .take(MAX_COVERS)
        .collect()
}

/// A curtain fit to keep, or none: its address on the local network, its ids
/// those of its family, its names cleaned and cut. Every family is named, so
/// one added later cannot slip through unchecked.
fn clean_cover(mut c: Cover) -> Option<Cover> {
    let prefix = format!("{}:", c.kind.family().id());
    if ![&c.id, &c.hub]
        .into_iter()
        .all(|id| fits(id, MAX_DEVICE) && id.starts_with(&prefix))
    {
        return None;
    }
    let ip: Ipv4Addr = c.ip.parse().ok()?;
    if !is_lan(ip) {
        return None;
    }
    let sound = match &c.kind {
        CoverKind::Somfy { url } => fits(url, MAX_DEVICE),
        CoverKind::Tuya { version } => version.len() <= 16,
        CoverKind::Dirigera { device } | CoverKind::Bond { device } => fits(device, MAX_DEVICE),
        CoverKind::Motion { mac, device_type } => fits(mac, 32) && fits(device_type, 16),
        CoverKind::Shelly { .. } | CoverKind::PowerView { .. } => true,
    };
    if !sound {
        return None;
    }
    c.ip = ip.to_string();
    c.model = clean_text(&c.model, MAX_MODEL);
    c.name = clean_text(&c.name, MAX_NAME);
    c.favorite = c.favorite.filter(|&p| p <= 100 && c.positionable);
    Some(c)
}

/// Leave a bulb's family with nothing this computer was granted: no Hue
/// username or streaming key, no Nanoleaf token, no Tuya key, as
/// `secrets.rs` blanks them for the window: this part of an offer is in the
/// clear. Every family is named, so one added later with a credential cannot
/// slip through unseen. The Hue bridge's pinned certificate goes too: it
/// comes sealed, with the username.
fn blank(kind: &mut DeviceKind) {
    match kind {
        DeviceKind::Yeelight | DeviceKind::Wiz | DeviceKind::Lifx { .. } | DeviceKind::Govee => {}
        DeviceKind::Hue {
            username,
            cert,
            clientkey,
            ..
        } => {
            username.clear();
            cert.clear();
            clientkey.clear();
        }
        DeviceKind::Nanoleaf { token } => token.clear(),
        DeviceKind::Tuya { key, .. } => key.clear(),
    }
}

/// Whether `s` is an id fit to read: present, short, printable.
fn fits(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

/// A bulb fit to keep, or none: its address on the local network, its
/// names cleaned and cut, its credentials blanked.
fn clean_bulb(mut b: SharedBulb) -> Option<SharedBulb> {
    if !fits(&b.device_id, MAX_DEVICE) {
        return None;
    }
    let ip: Ipv4Addr = b.ip.parse().ok()?;
    if !is_lan(ip) {
        return None;
    }
    b.ip = ip.to_string();
    b.model = clean_text(&b.model, MAX_MODEL);
    b.name = clean_text(&b.name, MAX_NAME);
    let sound = match &b.kind {
        DeviceKind::Lifx { target } => target.len() <= 32,
        DeviceKind::Hue { light, .. } => light.len() <= MAX_ID,
        DeviceKind::Tuya { version, .. } => version.len() <= 16,
        _ => true,
    };
    if !sound {
        return None;
    }
    blank(&mut b.kind);
    Some(b)
}

/// A share message as it goes on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Packet {
    /// [`PROTOCOL`]. An announcement has `lueur` in its place, so neither
    /// reads as the other.
    share: u32,
    /// The sending instance.
    id: String,
    #[serde(flatten)]
    say: Say,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "lowercase")]
enum Say {
    /// This computer takes bulbs now.
    Visible {
        host: String,
        /// The public key to seal credentials with (`share_keys.rs`).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        key: String,
    },
    /// It no longer does.
    Hidden {},
    /// These bulbs and curtains, for the instance `to`. A version of Lueur
    /// from before the curtains takes the bulbs and ignores the rest.
    Offer {
        gift: String,
        host: String,
        to: String,
        bulbs: Vec<SharedBulb>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        covers: Vec<Cover>,
        /// What they need to be driven, sealed for `to`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        keys: String,
    },
    /// What the user of `to`'s offer `gift` said.
    Answer {
        gift: String,
        to: String,
        accepted: bool,
    },
}

impl Packet {
    fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Read a share message heard on the network. Anything malformed, too
    /// large or of another version is `None`, and so is an offer with a bulb
    /// or a curtain that is not fit to keep: it is taken whole or not at all.
    fn decode(bytes: &[u8]) -> Option<Packet> {
        if bytes.len() > MAX_DATAGRAM {
            return None;
        }
        let mut p: Packet = serde_json::from_slice(bytes).ok()?;
        if p.share != PROTOCOL || !fits(&p.id, MAX_ID) {
            return None;
        }
        match &mut p.say {
            Say::Visible { host, key } => {
                *host = clean_host(host);
                // One that is no key is as none.
                if share_keys::code(key).is_empty() {
                    key.clear();
                }
            }
            Say::Hidden {} => {}
            Say::Offer {
                gift,
                host,
                to,
                bulbs,
                covers,
                keys: _,
            } => {
                if !fits(gift, MAX_ID)
                    || !fits(to, MAX_ID)
                    || (bulbs.is_empty() && covers.is_empty())
                    || bulbs.len() > MAX_BULBS
                    || covers.len() > MAX_COVERS
                {
                    return None;
                }
                *host = clean_host(host);
                let mut kept: Vec<SharedBulb> = Vec::with_capacity(bulbs.len());
                for b in std::mem::take(bulbs) {
                    let b = clean_bulb(b)?;
                    if !kept.iter().any(|k| k.device_id == b.device_id) {
                        kept.push(b);
                    }
                }
                *bulbs = kept;
                let mut hung: Vec<Cover> = Vec::with_capacity(covers.len());
                for c in std::mem::take(covers) {
                    let c = clean_cover(c)?;
                    if !hung.iter().any(|k| k.id == c.id) {
                        hung.push(c);
                    }
                }
                *covers = hung;
            }
            Say::Answer { gift, to, .. } => {
                if !fits(gift, MAX_ID) || !fits(to, MAX_ID) {
                    return None;
                }
            }
        }
        Some(p)
    }
}

/// Which offer credentials were sealed for: they open with no other.
fn seal_context(from: &str, to: &str, gift: &str) -> String {
    format!("{from}\n{to}\n{gift}")
}

/// Where a message goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// To every computer on the network, at `peers::PORT`.
    Broadcast,
    /// To one computer, at the address it spoke from.
    To(SocketAddrV4),
}

struct Peer {
    id: String,
    host: String,
    key: String,
    addr: SocketAddrV4,
    heard: Instant,
}

/// An offer waiting here for the user.
struct Pending {
    offer: Offer,
    /// The credentials that came with it, not for the window.
    pairings: Pairings,
    /// The sending instance.
    from: String,
    addr: SocketAddrV4,
    arrived: Instant,
}

/// An offer the user answered here, kept to answer its copies again.
struct Decided {
    gift: String,
    from: String,
    accepted: bool,
    at: Instant,
}

/// An offer sent from here.
struct Outgoing {
    to: String,
    gift: String,
    addr: SocketAddrV4,
    /// The message itself, sent again until it is answered.
    bytes: Vec<u8>,
    started: Instant,
    last: Option<Instant>,
    sent: Sent,
}

/// What this computer knows of the sharing going on. Every method takes the
/// time, so the rules are tested without waiting.
struct Inner {
    me: String,
    host: String,
    visible_until: Option<Instant>,
    /// Drawn anew each time this computer becomes visible.
    pair: Option<KeyPair>,
    beaconed: Option<Instant>,
    /// The others still have to hear that this computer is hidden.
    hide: bool,
    peers: Vec<Peer>,
    offers: Vec<Pending>,
    decided: Vec<Decided>,
    sent: Vec<Outgoing>,
    /// Answers waiting to go out, each once.
    answers: Vec<(SocketAddrV4, Packet)>,
    /// Bumped whenever what [`Inner::status`] shows changes, but for the
    /// time left visible, which runs down by itself.
    version: u64,
}

impl Inner {
    fn new(me: String, host: String) -> Self {
        Inner {
            me,
            host: clean_host(&host),
            visible_until: None,
            pair: None,
            beaconed: None,
            hide: false,
            peers: Vec::new(),
            offers: Vec::new(),
            decided: Vec::new(),
            sent: Vec::new(),
            answers: Vec::new(),
            version: 0,
        }
    }

    fn packet(&self, say: Say) -> Packet {
        Packet {
            share: PROTOCOL,
            id: self.me.clone(),
            say,
        }
    }

    fn set_visible(&mut self, on: bool, now: Instant) {
        if on {
            if self.visible_until.is_none() {
                self.pair = KeyPair::new();
            }
            self.visible_until = Some(now + VISIBLE_FOR);
            // Said at once, rather than at the next beat.
            self.beaconed = None;
            self.hide = false;
            self.version += 1;
        } else {
            self.go_hidden();
        }
    }

    fn go_hidden(&mut self) {
        if self.visible_until.take().is_some() {
            self.pair = None;
            self.hide = true;
            self.version += 1;
        }
    }

    /// This computer's public key, while it is visible.
    fn public(&self) -> String {
        self.pair.as_ref().map(KeyPair::public).unwrap_or_default()
    }

    fn is_fresh(peer: &Peer, now: Instant) -> bool {
        now.saturating_duration_since(peer.heard) <= lease::EXPIRY
    }

    fn status(&self, now: Instant) -> ShareStatus {
        let mut visible: Vec<Visible> = self
            .peers
            .iter()
            .filter(|p| Self::is_fresh(p, now))
            .map(|p| Visible {
                id: p.id.clone(),
                host: p.host.clone(),
                code: share_keys::code(&p.key),
            })
            .collect();
        visible.sort_by(|a, b| a.host.cmp(&b.host).then_with(|| a.id.cmp(&b.id)));
        ShareStatus {
            host: self.host.clone(),
            code: share_keys::code(&self.public()),
            visible_left: self.visible_until.map(|t| t.saturating_duration_since(now)),
            visible,
            offers: self.offers.iter().map(|o| o.offer.clone()).collect(),
            sent: self.sent.iter().map(|s| (s.to.clone(), s.sent)).collect(),
        }
    }

    /// Take in a share message heard from `from`.
    fn hear(&mut self, bytes: &[u8], from: SocketAddrV4, now: Instant) {
        if !is_lan(*from.ip()) {
            return;
        }
        let Some(p) = Packet::decode(bytes) else {
            return;
        };
        if p.id == self.me {
            return;
        }
        match p.say {
            Say::Visible { host, key } => self.seen(p.id, host, key, from, now),
            Say::Hidden {} => {
                let before = self.peers.len();
                self.peers.retain(|x| x.id != p.id);
                if self.peers.len() != before {
                    self.version += 1;
                }
            }
            Say::Offer {
                gift,
                host,
                to,
                bulbs,
                covers,
                keys,
            } if to == self.me => {
                let offer = Offer {
                    id: gift,
                    host,
                    gift: Gift { bulbs, covers },
                    opened: Vec::new(),
                };
                self.offered(p.id, offer, &keys, from, now);
            }
            Say::Answer { gift, to, accepted } if to == self.me => {
                self.answered(&p.id, &gift, accepted);
            }
            Say::Offer { .. } | Say::Answer { .. } => {}
        }
    }

    fn seen(&mut self, id: String, host: String, key: String, addr: SocketAddrV4, now: Instant) {
        if let Some(peer) = self.peers.iter_mut().find(|x| x.id == id) {
            if peer.host != host || peer.key != key {
                peer.host = host;
                peer.key = key;
                self.version += 1;
            }
            peer.addr = addr;
            peer.heard = now;
            return;
        }
        // A full list makes room only by forgetting who fell silent: a flood
        // of new names must not push out a computer the user is looking at.
        if self.peers.len() >= MAX_VISIBLE {
            self.forget_silent(now);
            if self.peers.len() >= MAX_VISIBLE {
                return;
            }
        }
        self.peers.push(Peer {
            id,
            host,
            key,
            addr,
            heard: now,
        });
        self.version += 1;
    }

    fn forget_silent(&mut self, now: Instant) {
        let before = self.peers.len();
        self.peers.retain(|p| Self::is_fresh(p, now));
        if self.peers.len() != before {
            self.version += 1;
        }
    }

    fn offered(
        &mut self,
        from: String,
        mut offer: Offer,
        keys: &str,
        addr: SocketAddrV4,
        now: Instant,
    ) {
        let gift = &offer.id;
        // A copy of an offer already decided: the answer may have been lost,
        // so it goes again, even once this computer is hidden.
        if let Some(accepted) = self
            .decided
            .iter()
            .find(|d| d.gift == *gift && d.from == from)
            .map(|d| d.accepted)
        {
            self.queue_answer(addr, &from, gift, accepted);
            return;
        }
        // A copy of an offer waiting here.
        if let Some(o) = self.offers.iter_mut().find(|o| o.offer.id == *gift) {
            if o.from == from {
                o.addr = addr;
            }
            // Another sender with the same id would be answered in the
            // first one's place: it is ignored.
            return;
        }
        if self.visible_until.is_none() {
            return;
        }
        // The sender changed its mind: its new offer replaces the last.
        self.offers.retain(|o| o.from != from);
        if self.offers.len() >= MAX_OFFERS {
            return;
        }
        // Unreadable (sealed for a key drawn since), it is an offer without:
        // the window says what then has to be paired.
        let context = seal_context(&from, &self.me, &offer.id);
        let pairings = self
            .pair
            .as_ref()
            .and_then(|pair| pair.open(keys, &context))
            .map(|p| share_keys::of_gift(p, &offer.gift))
            .unwrap_or_default();
        offer.opened = share_keys::opened(&pairings, &offer.gift);
        self.offers.push(Pending {
            offer,
            pairings,
            from,
            addr,
            arrived: now,
        });
        self.version += 1;
    }

    fn answered(&mut self, from: &str, gift: &str, accepted: bool) {
        let Some(s) = self
            .sent
            .iter_mut()
            .find(|s| s.to == from && s.gift == gift)
        else {
            return;
        };
        // An answer that comes after the sender gave up still says what
        // happened: the bulbs may well be on the other computer now.
        if matches!(s.sent, Sent::Waiting | Sent::Unanswered) {
            s.sent = if accepted {
                Sent::Accepted
            } else {
                Sent::Refused
            };
            s.bytes = Vec::new();
            self.version += 1;
        }
    }

    fn queue_answer(&mut self, addr: SocketAddrV4, to: &str, gift: &str, accepted: bool) {
        if self.answers.len() >= MAX_ANSWERS {
            return;
        }
        let p = self.packet(Say::Answer {
            gift: gift.to_string(),
            to: to.to_string(),
            accepted,
        });
        self.answers.push((addr, p));
    }

    fn send(
        &mut self,
        to: &str,
        code: &str,
        Gift { bulbs, covers }: Gift,
        pairings: &Pairings,
        gift: String,
        now: Instant,
    ) -> AppResult<()> {
        // Under another code than the one shown, it is another computer.
        let Some((addr, key)) = self
            .peers
            .iter()
            .find(|p| p.id == to && Self::is_fresh(p, now) && share_keys::code(&p.key) == code)
            .map(|p| (p.addr, p.key.clone()))
        else {
            return Err(AppError::new("share_gone"));
        };
        if bulbs.is_empty() && covers.is_empty() {
            return Err(AppError::new("share_no_bulbs"));
        }
        let too_many = || AppError::new("share_too_many").subject(MAX_BULBS.to_string());
        if bulbs.len() > MAX_BULBS || covers.len() > MAX_COVERS {
            return Err(too_many());
        }
        let context = seal_context(&self.me, to, &gift);
        let keys = if *pairings == Pairings::default() {
            String::new()
        } else {
            share_keys::seal(&key, &context, pairings).unwrap_or_default()
        };
        let bytes = self
            .packet(Say::Offer {
                gift: gift.clone(),
                host: self.host.clone(),
                to: to.to_string(),
                bulbs,
                covers,
                keys,
            })
            .encode();
        let most = if key.is_empty() {
            MAX_DATAGRAM_BEFORE
        } else {
            MAX_DATAGRAM
        };
        if bytes.is_empty() || bytes.len() > most {
            return Err(too_many());
        }
        self.sent.retain(|s| s.to != to);
        if self.sent.len() >= MAX_SENT {
            self.sent.remove(0);
        }
        self.sent.push(Outgoing {
            to: to.to_string(),
            gift,
            addr,
            bytes,
            started: now,
            last: None,
            sent: Sent::Waiting,
        });
        self.version += 1;
        Ok(())
    }

    fn answer(&mut self, gift: &str, accept: bool, now: Instant) -> AppResult<(Gift, Pairings)> {
        let Some(i) = self.offers.iter().position(|o| o.offer.id == gift) else {
            return Err(AppError::new("share_gone"));
        };
        let p = self.offers.remove(i);
        if self.decided.len() >= MAX_DECIDED {
            self.decided.remove(0);
        }
        self.decided.push(Decided {
            gift: p.offer.id.clone(),
            from: p.from.clone(),
            accepted: accept,
            at: now,
        });
        self.queue_answer(p.addr, &p.from, gift, accept);
        self.version += 1;
        if !accept {
            return Ok(Default::default());
        }
        // The bulbs it waited for came: nobody else should send any by
        // surprise. The other offers already here stay to be answered.
        self.go_hidden();
        Ok((p.offer.gift, p.pairings))
    }

    /// Let time pass: visibility, computers, offers and the wait for an
    /// answer run out.
    fn tick(&mut self, now: Instant) {
        if self.visible_until.is_some_and(|t| now >= t) {
            self.go_hidden();
        }
        self.forget_silent(now);
        let before = self.offers.len();
        self.offers
            .retain(|o| now.saturating_duration_since(o.arrived) < OFFER_LIFE);
        if self.offers.len() != before {
            self.version += 1;
        }
        self.decided
            .retain(|d| now.saturating_duration_since(d.at) < OFFER_LIFE);
        for s in &mut self.sent {
            if s.sent == Sent::Waiting && now.saturating_duration_since(s.started) >= GIVE_UP {
                s.sent = Sent::Unanswered;
                s.bytes = Vec::new();
                self.version += 1;
            }
        }
    }

    /// What to send now: whether this computer is visible, the answers, and
    /// the offers still waiting for one, each every [`lease::HEARTBEAT`].
    fn outgoing(&mut self, now: Instant) -> Vec<(Target, Vec<u8>)> {
        let mut out = Vec::new();
        if std::mem::take(&mut self.hide) {
            out.push((Target::Broadcast, self.packet(Say::Hidden {}).encode()));
        }
        if self.visible_until.is_some()
            && self
                .beaconed
                .is_none_or(|t| now.saturating_duration_since(t) >= lease::HEARTBEAT)
        {
            self.beaconed = Some(now);
            let (host, key) = (self.host.clone(), self.public());
            out.push((
                Target::Broadcast,
                self.packet(Say::Visible { host, key }).encode(),
            ));
        }
        for (addr, p) in self.answers.drain(..) {
            out.push((Target::To(addr), p.encode()));
        }
        for s in &mut self.sent {
            if s.sent != Sent::Waiting
                || s.last
                    .is_some_and(|t| now.saturating_duration_since(t) < lease::HEARTBEAT)
            {
                continue;
            }
            // Wherever the receiver speaks from now.
            if let Some(p) = self.peers.iter().find(|p| p.id == s.to) {
                s.addr = p.addr;
            }
            s.last = Some(now);
            out.push((Target::To(s.addr), s.bytes.clone()));
        }
        out
    }

    /// The app quits: what tells the others this computer is no longer
    /// visible, if it was.
    fn leave(&mut self) -> Option<Vec<u8>> {
        let was = self.visible_until.take().is_some() | std::mem::take(&mut self.hide);
        was.then(|| self.packet(Say::Hidden {}).encode())
    }
}

/// The sharing going on, shared by the commands and the thread that talks to
/// the other instances (`peers.rs`).
pub struct Table(Mutex<Inner>);

impl Table {
    /// `me` names this instance, as its claims on bulbs do; `host` the
    /// computer.
    pub fn new(me: impl Into<String>, host: impl Into<String>) -> Self {
        Table(Mutex::new(Inner::new(me.into(), host.into())))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Take in what another instance sent, unless it is not a share message.
    pub(crate) fn hear(&self, bytes: &[u8], from: SocketAddrV4) {
        self.lock().hear(bytes, from, Instant::now());
    }

    /// Let time pass; called a few times a second.
    pub(crate) fn tick(&self) {
        self.lock().tick(Instant::now());
    }

    /// What to send now.
    pub(crate) fn outgoing(&self) -> Vec<(Target, Vec<u8>)> {
        self.lock().outgoing(Instant::now())
    }

    /// What to broadcast as the app quits, if anything.
    pub(crate) fn leave(&self) -> Option<Vec<u8>> {
        self.lock().leave()
    }

    /// Changes whenever what the Share page shows does, but for the time
    /// left visible.
    pub(crate) fn version(&self) -> u64 {
        self.lock().version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets;
    use lueur_core::config::DeviceBinding;
    use lueur_core::device::lease::Announce;
    use lueur_core::geometry::{Light, Vec2};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn addr(last: u8) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, last), 47_474)
    }

    fn bulb(n: u8) -> SharedBulb {
        SharedBulb {
            device_id: format!("0x00000000000{n}"),
            ip: format!("192.168.1.{}", 100 + n),
            port: 55_443,
            model: "color".into(),
            name: format!("Lamp {n}"),
            kind: DeviceKind::Yeelight,
        }
    }

    fn cover(id: &str, hub: &str, kind: CoverKind) -> Cover {
        Cover {
            id: id.into(),
            hub: hub.into(),
            name: "Baie vitrée".into(),
            model: "Volet".into(),
            ip: "192.168.1.40".into(),
            port: 8443,
            kind,
            positionable: true,
            favorite: Some(40),
        }
    }

    /// One curtain of every family.
    fn covers() -> Vec<Cover> {
        vec![
            cover(
                "somfy:io://2001-1234-5678/1",
                "somfy:2001-1234-5678",
                CoverKind::Somfy {
                    url: "io://2001-1234-5678/1".into(),
                },
            ),
            cover(
                "tuya:bf12",
                "tuya:bf12",
                CoverKind::Tuya {
                    version: "3.3".into(),
                },
            ),
            cover(
                "shelly:aabb:0",
                "shelly:aabb",
                CoverKind::Shelly {
                    channel: 0,
                    generation: 2,
                },
            ),
            cover(
                "dirigera:b1_1",
                "dirigera:hub",
                CoverKind::Dirigera {
                    device: "b1_1".into(),
                },
            ),
            cover(
                "powerview:s1:4",
                "powerview:s1",
                CoverKind::PowerView {
                    shade: 4,
                    shape: 7,
                    generation: 3,
                },
            ),
            cover(
                "motion:aabbccddeeff0001",
                "motion:aabbccddeeff",
                CoverKind::Motion {
                    mac: "aabbccddeeff0001".into(),
                    device_type: "10000000".into(),
                },
            ),
            cover(
                "bond:ZZ1:d1",
                "bond:ZZ1",
                CoverKind::Bond {
                    device: "d1".into(),
                },
            ),
        ]
    }

    fn bulbs(bulbs: Vec<SharedBulb>) -> Gift {
        Gift {
            bulbs,
            covers: Vec::new(),
        }
    }

    /// Two computers, `a` at .1 and `b` at .2.
    fn pair() -> (Inner, Inner) {
        (
            Inner::new("a".into(), "PC-A".into()),
            Inner::new("b".into(), "PC-B".into()),
        )
    }

    /// Offer `gift` from `a` to `to` under the code `a` shows, without
    /// credentials.
    fn offer(a: &mut Inner, to: &str, gift: Gift, id: String, now: Instant) -> AppResult<()> {
        let visible = a.status(now).visible;
        let code = visible.into_iter().find(|v| v.id == to).map(|v| v.code);
        let code = code.unwrap_or_default();
        a.send(to, &code, gift, &Pairings::default(), id, now)
    }

    /// Deliver what `from` (at `at`) sends now to `to` (at `to_at`).
    fn relay(
        from: &mut Inner,
        at: SocketAddrV4,
        to: &mut Inner,
        to_at: SocketAddrV4,
        now: Instant,
    ) {
        for (target, bytes) in from.outgoing(now) {
            if target == Target::Broadcast || target == Target::To(to_at) {
                to.hear(&bytes, at, now);
            }
        }
    }

    fn offer_bytes(from: &str, to: &str, gift: &str, bulbs: Vec<SharedBulb>) -> Vec<u8> {
        full_offer_bytes(from, to, gift, bulbs, Vec::new())
    }

    fn full_offer_bytes(
        from: &str,
        to: &str,
        gift: &str,
        bulbs: Vec<SharedBulb>,
        covers: Vec<Cover>,
    ) -> Vec<u8> {
        Packet {
            share: PROTOCOL,
            id: from.into(),
            say: Say::Offer {
                gift: gift.into(),
                host: "PC".into(),
                to: to.into(),
                bulbs,
                covers,
                keys: String::new(),
            },
        }
        .encode()
    }

    #[test]
    fn every_message_survives_the_wire() {
        let says = [
            Say::Visible {
                host: "Salon".into(),
                key: KeyPair::new().unwrap().public(),
            },
            Say::Hidden {},
            Say::Offer {
                gift: "g".into(),
                host: "Salon".into(),
                to: "b".into(),
                bulbs: vec![bulb(1), bulb(2)],
                covers: covers(),
                keys: "sealed".into(),
            },
            Say::Answer {
                gift: "g".into(),
                to: "b".into(),
                accepted: true,
            },
        ];
        for say in says {
            let p = Packet {
                share: PROTOCOL,
                id: "a".into(),
                say,
            };
            assert_eq!(Packet::decode(&p.encode()), Some(p));
        }
    }

    #[test]
    fn a_share_message_is_never_an_announcement_nor_the_reverse() {
        let p = Packet {
            share: PROTOCOL,
            id: "a".into(),
            say: Say::Visible {
                host: "Salon".into(),
                key: String::new(),
            },
        };
        assert!(Announce::decode(&p.encode()).is_none());
        let offer = offer_bytes("a", "b", "g", vec![bulb(1)]);
        assert!(Announce::decode(&offer).is_none());
        let a = Announce {
            lueur: lease::PROTOCOL,
            id: "a".into(),
            host: "Salon".into(),
            claims: Vec::new(),
            ask: false,
            known: Vec::new(),
        };
        assert!(Packet::decode(&a.encode()).is_none());
    }

    #[test]
    fn junk_and_oversize_messages_are_dropped() {
        assert!(Packet::decode(b"not json").is_none());
        assert!(Packet::decode(br#"{"share":1,"id":"a","say":"dance"}"#).is_none());
        assert!(Packet::decode(br#"{"share":2,"id":"a","say":"hidden"}"#).is_none());
        assert!(Packet::decode(br#"{"share":1,"id":"","say":"hidden"}"#).is_none());
        assert!(Packet::decode(br#"{"share":1,"id":"a","say":"hidden"}"#).is_some());
        assert!(Packet::decode(&vec![b' '; MAX_DATAGRAM + 1]).is_none());
        let long = "x".repeat(MAX_ID + 1);
        let p = Packet {
            share: PROTOCOL,
            id: long,
            say: Say::Hidden {},
        };
        assert!(Packet::decode(&p.encode()).is_none());
        // An unknown family makes the offer unreadable, not a guess.
        let odd = String::from_utf8(offer_bytes("a", "b", "g", vec![bulb(1)]))
            .unwrap()
            .replace("yeelight", "toaster");
        assert!(Packet::decode(odd.as_bytes()).is_none());
    }

    #[test]
    fn a_full_offer_fits_in_one_message() {
        let mut bulbs: Vec<SharedBulb> = (0..MAX_BULBS as u8).map(bulb).collect();
        for b in &mut bulbs {
            b.device_id = format!("tuya:{}", "e".repeat(22));
            b.name = "Lampe du salon, près de la fenêtre".into();
            b.kind = DeviceKind::Tuya {
                key: String::new(),
                version: "3.4".into(),
                dps: Default::default(),
            };
        }
        let shutters = (0..MAX_COVERS).map(|n| {
            let url = format!("io://2001-1234-5678/1234{n:04}#1");
            cover(
                &format!("somfy:{url}"),
                "somfy:2001-1234-5678",
                CoverKind::Somfy { url },
            )
        });
        let bytes = full_offer_bytes("a", "b", "g", bulbs, shutters.collect());
        assert!(bytes.len() <= MAX_DATAGRAM, "{}", bytes.len());
        assert!(Packet::decode(&bytes).is_some());
    }

    #[test]
    fn credentials_are_blanked_on_arrival() {
        let mut hue = bulb(1);
        hue.device_id = "hue:b1:3".into();
        hue.kind = DeviceKind::Hue {
            username: "hue-secret".into(),
            light: "3".into(),
            cert: "c1".repeat(32),
            clientkey: "hue-secret-key".into(),
        };
        let mut nano = bulb(2);
        nano.device_id = "nanoleaf:n1".into();
        nano.kind = DeviceKind::Nanoleaf {
            token: "nano-secret".into(),
        };
        let mut tuya = bulb(3);
        tuya.device_id = "tuya:t1".into();
        tuya.kind = DeviceKind::Tuya {
            key: "tuya-secret".into(),
            version: "3.3".into(),
            dps: Default::default(),
        };
        let (_, mut b) = pair();
        let t0 = Instant::now();
        b.set_visible(true, t0);
        b.hear(
            &offer_bytes("a", "b", "g", vec![hue, nano, tuya]),
            addr(1),
            t0,
        );
        let offer = &b.status(t0).offers[0];
        assert_eq!(offer.gift.bulbs.len(), 3);
        let json = serde_json::to_string(&offer.gift.bulbs).unwrap();
        assert!(!json.contains("secret"), "{json}");
        assert!(!json.contains("c1c1"), "{json}");
        // The family and where it lives on the bridge come through.
        assert!(matches!(&offer.gift.bulbs[0].kind, DeviceKind::Hue { light, .. } if light == "3"));
    }

    #[test]
    fn blanking_here_matches_what_the_window_gets() {
        let kinds = [
            DeviceKind::Hue {
                username: "u".into(),
                light: "3".into(),
                cert: String::new(),
                clientkey: "k".into(),
            },
            DeviceKind::Nanoleaf { token: "t".into() },
            DeviceKind::Tuya {
                key: "k".into(),
                version: "3.3".into(),
                dps: Default::default(),
            },
            DeviceKind::Lifx {
                target: "d073d5000001".into(),
            },
        ];
        for kind in kinds {
            let cfg = AppConfig {
                bindings: vec![binding("l", "d", kind.clone())],
                ..AppConfig::default()
            };
            let mut here = kind;
            blank(&mut here);
            assert_eq!(secrets::redact_config(&cfg).bindings[0].kind, here);
        }
    }

    #[test]
    fn offers_are_refused_unless_visible_for_us_and_on_the_network() {
        let t0 = Instant::now();
        let (_, mut b) = pair();
        let good = offer_bytes("a", "b", "g", vec![bulb(1)]);
        // Hidden: nothing arrives.
        b.hear(&good, addr(1), t0);
        assert!(b.offers.is_empty());
        b.set_visible(true, t0);
        // For someone else.
        b.hear(&offer_bytes("a", "c", "g", vec![bulb(1)]), addr(1), t0);
        // From outside the network.
        b.hear(
            &good,
            SocketAddrV4::new(Ipv4Addr::new(8, 8, 8, 8), 47_474),
            t0,
        );
        // A bulb on the internet spoils the whole offer.
        let mut public = bulb(2);
        public.ip = "8.8.8.8".into();
        b.hear(
            &offer_bytes("a", "b", "g", vec![bulb(1), public]),
            addr(1),
            t0,
        );
        let mut named = bulb(2);
        named.ip = "lamp.example.com".into();
        b.hear(&offer_bytes("a", "b", "g", vec![named]), addr(1), t0);
        // Too many bulbs, or none.
        let crowd: Vec<SharedBulb> = (0..=MAX_BULBS as u8).map(bulb).collect();
        b.hear(&offer_bytes("a", "b", "g", crowd), addr(1), t0);
        b.hear(&offer_bytes("a", "b", "g", Vec::new()), addr(1), t0);
        assert!(b.offers.is_empty());
        b.hear(&good, addr(1), t0);
        assert_eq!(b.offers.len(), 1);
    }

    #[test]
    fn names_are_cleaned_and_cut() {
        let t0 = Instant::now();
        let (_, mut b) = pair();
        b.set_visible(true, t0);
        let mut odd = bulb(1);
        odd.name = format!("\u{202E}{}\u{7}", "é".repeat(200));
        b.hear(&offer_bytes("a", "b", "g", vec![odd, bulb(1)]), addr(1), t0);
        let bulbs = &b.status(t0).offers[0].gift.bulbs;
        assert_eq!(bulbs.len(), 1, "the same bulb twice is kept once");
        assert_eq!(bulbs[0].name, "é".repeat(MAX_NAME));
    }

    #[test]
    fn an_offer_goes_out_until_it_is_answered() {
        let t0 = Instant::now();
        let (mut a, mut b) = pair();
        b.set_visible(true, t0);
        relay(&mut b, addr(2), &mut a, addr(1), t0);
        let seen = a.status(t0);
        assert_eq!(
            seen.visible,
            vec![Visible {
                id: "b".into(),
                host: "PC-B".into(),
                code: share_keys::code(&b.public()),
            }]
        );
        offer(&mut a, "b", bulbs(vec![bulb(1)]), "g1".into(), t0).unwrap();
        assert_eq!(a.status(t0).sent, vec![("b".into(), Sent::Waiting)]);
        relay(&mut a, addr(1), &mut b, addr(2), t0);
        let offer = b.status(t0).offers[0].clone();
        assert_eq!(offer.host, "PC-A");
        assert_eq!(offer.gift.bulbs, vec![bulb(1)]);
        // Sent again a second later, read once.
        assert!(a.outgoing(t0 + ms(500)).is_empty());
        relay(&mut a, addr(1), &mut b, addr(2), t0 + ms(1000));
        assert_eq!(b.offers.len(), 1);
        // Accepted: the bulbs come back, and b hides.
        let got = b.answer(&offer.id, true, t0 + ms(1100)).unwrap();
        assert_eq!(got, (bulbs(vec![bulb(1)]), Pairings::default()));
        assert_eq!(b.status(t0).visible_left, None);
        relay(&mut b, addr(2), &mut a, addr(1), t0 + ms(1100));
        let st = a.status(t0 + ms(1100));
        assert_eq!(st.sent, vec![("b".into(), Sent::Accepted)]);
        assert!(st.visible.is_empty(), "b said it is hidden");
        // Nothing more goes out for it.
        assert!(a.outgoing(t0 + ms(5000)).is_empty());
        // Answered twice is no more.
        assert!(b.answer(&offer.id, true, t0 + ms(1200)).is_err());
    }

    #[test]
    fn a_lost_answer_is_sent_again_when_the_offer_comes_again() {
        let t0 = Instant::now();
        let (mut a, mut b) = pair();
        b.set_visible(true, t0);
        relay(&mut b, addr(2), &mut a, addr(1), t0);
        offer(&mut a, "b", bulbs(vec![bulb(1)]), "g1".into(), t0).unwrap();
        relay(&mut a, addr(1), &mut b, addr(2), t0);
        let id = b.offers[0].offer.id.clone();
        assert!(b.answer(&id, false, t0).unwrap().0.is_empty());
        // The answer is lost.
        let _ = b.outgoing(t0);
        relay(&mut a, addr(1), &mut b, addr(2), t0 + ms(1000));
        assert!(b.offers.is_empty(), "a decided offer does not come back");
        relay(&mut b, addr(2), &mut a, addr(1), t0 + ms(1000));
        assert_eq!(a.status(t0).sent, vec![("b".into(), Sent::Refused)]);
        // Refused, b stays visible.
        assert!(b.visible_until.is_some());
    }

    #[test]
    fn an_offer_nobody_answers_gives_up() {
        let t0 = Instant::now();
        let (mut a, mut b) = pair();
        b.set_visible(true, t0);
        relay(&mut b, addr(2), &mut a, addr(1), t0);
        offer(&mut a, "b", bulbs(vec![bulb(1)]), "g1".into(), t0).unwrap();
        let v = a.version;
        a.tick(t0 + GIVE_UP);
        assert!(a.version > v);
        assert_eq!(a.status(t0).sent, vec![("b".into(), Sent::Unanswered)]);
        assert!(
            a.outgoing(t0 + GIVE_UP)
                .iter()
                .all(|(t, _)| *t == Target::Broadcast)
        );
        // Sending to a computer no longer heard fails at once.
        assert_eq!(
            offer(&mut a, "b", bulbs(vec![bulb(1)]), "g2".into(), t0 + GIVE_UP)
                .unwrap_err()
                .code,
            "share_gone"
        );
        assert_eq!(
            offer(&mut a, "nobody", bulbs(vec![bulb(1)]), "g3".into(), t0)
                .unwrap_err()
                .code,
            "share_gone"
        );
    }

    #[test]
    fn computers_offers_and_visibility_run_out() {
        let t0 = Instant::now();
        let (mut a, mut b) = pair();
        b.set_visible(true, t0);
        relay(&mut b, addr(2), &mut a, addr(1), t0);
        a.tick(t0 + lease::EXPIRY);
        assert_eq!(a.status(t0 + lease::EXPIRY).visible.len(), 1);
        let v = a.version;
        a.tick(t0 + lease::EXPIRY + ms(100));
        assert!(a.status(t0 + lease::EXPIRY + ms(100)).visible.is_empty());
        assert!(a.version > v);

        b.hear(&offer_bytes("a", "b", "g", vec![bulb(1)]), addr(1), t0);
        b.tick(t0 + OFFER_LIFE - ms(1));
        assert_eq!(b.offers.len(), 1);
        b.tick(t0 + OFFER_LIFE);
        assert!(b.offers.is_empty());

        let left = b.status(t0 + ms(1000)).visible_left.unwrap();
        assert_eq!(left, VISIBLE_FOR - ms(1000));
        b.tick(t0 + VISIBLE_FOR);
        assert_eq!(b.status(t0 + VISIBLE_FOR).visible_left, None);
        let out = b.outgoing(t0 + VISIBLE_FOR);
        assert_eq!(out.len(), 1, "one word that it is hidden, no beacon");
        assert_eq!(Packet::decode(&out[0].1).unwrap().say, Say::Hidden {});
        assert!(b.outgoing(t0 + VISIBLE_FOR + ms(2000)).is_empty());
    }

    #[test]
    fn a_visible_computer_beats_every_second_and_says_goodbye() {
        let t0 = Instant::now();
        let (_, mut b) = pair();
        assert!(b.outgoing(t0).is_empty(), "hidden, it keeps quiet");
        b.set_visible(true, t0);
        assert_eq!(b.outgoing(t0).len(), 1);
        assert!(b.outgoing(t0 + ms(500)).is_empty());
        assert_eq!(b.outgoing(t0 + ms(1000)).len(), 1);
        assert!(b.leave().is_some());
        assert!(b.leave().is_none());
        assert!(b.outgoing(t0 + ms(3000)).is_empty());
    }

    #[test]
    fn a_new_offer_replaces_the_last_and_crowds_stay_bounded() {
        let t0 = Instant::now();
        let (_, mut b) = pair();
        b.set_visible(true, t0);
        b.hear(&offer_bytes("a", "b", "g1", vec![bulb(1)]), addr(1), t0);
        b.hear(&offer_bytes("a", "b", "g2", vec![bulb(2)]), addr(1), t0);
        assert_eq!(b.offers.len(), 1);
        assert_eq!(b.offers[0].offer.id, "g2");
        // Another sender reusing that id is not mistaken for it.
        b.hear(&offer_bytes("x", "b", "g2", vec![bulb(3)]), addr(9), t0);
        assert_eq!(b.offers.len(), 1);
        for i in 0..20 {
            b.hear(
                &offer_bytes(&format!("p{i}"), "b", &format!("h{i}"), vec![bulb(1)]),
                addr(10 + i),
                t0,
            );
        }
        assert_eq!(b.offers.len(), MAX_OFFERS);
        assert_eq!(b.offers[0].offer.id, "g2", "the first ones stay");
        for i in 0..(MAX_VISIBLE + 10) {
            let p = Packet {
                share: PROTOCOL,
                id: format!("p{i}"),
                say: Say::Visible {
                    host: String::new(),
                    key: String::new(),
                },
            };
            b.hear(&p.encode(), addr(1), t0);
        }
        assert_eq!(b.peers.len(), MAX_VISIBLE);
        // Our own echo is not a computer.
        let (mut a, _) = pair();
        a.set_visible(true, t0);
        for (_, bytes) in a.outgoing(t0) {
            a.hear(&bytes, addr(1), t0);
        }
        assert!(a.peers.is_empty());
    }

    fn binding(light: &str, device: &str, kind: DeviceKind) -> DeviceBinding {
        DeviceBinding {
            light_id: light.into(),
            device_id: device.into(),
            ip: "192.168.1.7".into(),
            port: 80,
            model: "m".into(),
            name: "bulb name".into(),
            kind,
        }
    }

    fn light(id: &str, name: &str) -> Light {
        Light {
            id: id.into(),
            name: name.into(),
            pos: Vec2::new(0.0, 0.0),
            height: 0.5,
            zone_override: None,
            enabled: true,
        }
    }

    #[test]
    fn what_is_sent_is_every_light_with_a_bulb_and_no_secret() {
        let mut cfg = AppConfig::default();
        cfg.room.lights = vec![light("l1", "Desk"), light("l2", "No bulb"), light("l3", "")];
        cfg.bindings = vec![
            binding(
                "l1",
                "hue:b1:3",
                DeviceKind::Hue {
                    username: "hue-secret".into(),
                    light: "3".into(),
                    cert: "c1".repeat(32),
                    clientkey: "hue-secret-key".into(),
                },
            ),
            binding(
                "l3",
                "tuya:t1",
                DeviceKind::Tuya {
                    key: "tuya-secret".into(),
                    version: "3.3".into(),
                    dps: Default::default(),
                },
            ),
            // A bulb whose light is gone from the room.
            binding("gone", "0x1", DeviceKind::Yeelight),
        ];
        let bulbs = bulbs_of(&cfg);
        let names: Vec<&str> = bulbs.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Desk", "bulb name"]);
        let json = serde_json::to_string(&bulbs).unwrap();
        assert!(!json.contains("secret"), "{json}");
        // What is sent is what the other computer takes.
        let (_, mut b) = pair();
        let t0 = Instant::now();
        b.set_visible(true, t0);
        b.hear(&offer_bytes("a", "b", "g", bulbs.clone()), addr(1), t0);
        assert_eq!(b.offers[0].offer.gift.bulbs, bulbs);
    }

    /// What the curtains of `offered` become on a computer that takes them,
    /// or none when the offer is dropped whole.
    fn received(offered: Vec<Cover>) -> Option<Vec<Cover>> {
        let t0 = Instant::now();
        let (_, mut b) = pair();
        b.set_visible(true, t0);
        let bytes = full_offer_bytes("a", "b", "g", vec![bulb(1)], offered);
        b.hear(&bytes, addr(1), t0);
        b.offers.pop().map(|o| o.offer.gift.covers)
    }

    #[test]
    fn curtains_of_every_family_travel_without_a_secret() {
        use lueur_core::cover::{CoverHub, Family, tuya::TuyaCover};
        let mut cfg = AppConfig {
            covers: covers(),
            ..AppConfig::default()
        };
        cfg.pairings.covers = vec![CoverHub {
            family: Family::Somfy,
            id: "somfy:2001-1234-5678".into(),
            name: "TaHoma".into(),
            ip: "192.168.1.40".into(),
            port: 8443,
            credential: "somfy-secret".into(),
            cert: "c1".repeat(32),
        }];
        cfg.pairings.tuya_covers = vec![TuyaCover {
            id: "bf12".into(),
            name: "Rideau".into(),
            key: "tuya-secret".into(),
            product: String::new(),
            dps: Default::default(),
        }];
        let sent = covers_of(&cfg);
        assert_eq!(sent, covers());
        let bytes = full_offer_bytes("a", "b", "g", Vec::new(), sent.clone());
        let json = String::from_utf8(bytes).unwrap();
        assert!(!json.contains("secret") && !json.contains("c1c1"), "{json}");
        assert_eq!(received(sent), Some(covers()));
    }

    #[test]
    fn a_room_with_curtains_alone_can_be_sent() {
        let t0 = Instant::now();
        let (mut a, mut b) = pair();
        b.set_visible(true, t0);
        relay(&mut b, addr(2), &mut a, addr(1), t0);
        let gift = Gift {
            bulbs: Vec::new(),
            covers: covers(),
        };
        offer(&mut a, "b", gift.clone(), "g1".into(), t0).unwrap();
        relay(&mut a, addr(1), &mut b, addr(2), t0);
        let id = b.offers[0].offer.id.clone();
        assert_eq!(b.answer(&id, true, t0).unwrap().0, gift);
        assert_eq!(
            offer(&mut a, "b", Gift::default(), "g2".into(), t0)
                .unwrap_err()
                .code,
            "share_no_bulbs"
        );
    }

    #[test]
    fn a_curtain_not_fit_to_keep_spoils_the_offer() {
        let bad = |change: fn(&mut Cover)| {
            let mut c = covers().remove(0);
            change(&mut c);
            received(vec![c])
        };
        assert!(bad(|_| {}).is_some());
        assert!(bad(|c| c.ip = "8.8.8.8".into()).is_none());
        assert!(bad(|c| c.ip = "box.example.com".into()).is_none());
        assert!(bad(|c| c.id = String::new()).is_none());
        // Another family's id, to pass for one of the curtains here.
        assert!(bad(|c| c.id = "tuya:bf12".into()).is_none());
        assert!(bad(|c| c.hub = "bond:ZZ1".into()).is_none());
        assert!(bad(|c| c.id = format!("somfy:{}", "x".repeat(MAX_DEVICE))).is_none());
        assert!(bad(|c| c.kind = CoverKind::Somfy { url: "a\nb".into() }).is_none());
        assert!(bad(|c| c.kind = CoverKind::Somfy { url: String::new() }).is_none());
        let many = |n: usize| {
            (0..n)
                .map(|n| Cover {
                    id: format!("bond:ZZ1:{n}"),
                    ..covers().remove(6)
                })
                .collect::<Vec<_>>()
        };
        assert!(received(many(MAX_COVERS)).is_some());
        assert!(received(many(MAX_COVERS + 1)).is_none());
        // One that would be refused is left behind rather than sent.
        let mut cfg = AppConfig {
            covers: many(MAX_COVERS + 9),
            ..AppConfig::default()
        };
        cfg.covers[0].ip = "8.8.8.8".into();
        let sent = covers_of(&cfg);
        assert_eq!(sent.len(), MAX_COVERS);
        assert_eq!(received(sent.clone()), Some(sent));
    }

    #[test]
    fn a_curtains_name_is_cleaned_and_it_comes_once() {
        let mut c = covers().remove(2);
        c.name = format!("\u{202E}{}\u{7}", "é".repeat(200));
        let got = received(vec![c, covers().remove(2)]).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "é".repeat(MAX_NAME));
    }

    /// A Lueur from before the curtains sends offers without the field, and
    /// reads ours as if it were not there.
    #[test]
    fn offers_pass_between_this_version_and_the_ones_before() {
        let old = offer_bytes("a", "b", "g", vec![bulb(1)]);
        assert!(!String::from_utf8(old.clone()).unwrap().contains("covers"));
        assert!(Packet::decode(&old).is_some());

        #[derive(Deserialize)]
        struct OldPacket {
            #[serde(flatten)]
            say: OldSay,
        }
        #[derive(Deserialize)]
        #[serde(tag = "say", rename_all = "lowercase")]
        enum OldSay {
            Offer { bulbs: Vec<SharedBulb> },
        }
        let new = full_offer_bytes("a", "b", "g", vec![bulb(1)], covers());
        let OldSay::Offer { bulbs } = serde_json::from_slice::<OldPacket>(&new).unwrap().say;
        assert_eq!(bulbs, vec![bulb(1)]);
    }

    /// A room with a Hue lamp, a Smart Life lamp and a TaHoma shutter, and
    /// everything this computer is paired with, more than the room uses.
    fn furnished() -> (Gift, Pairings) {
        use lueur_core::cover::{CoverHub, Family};
        use lueur_core::device::{HueBridge, NanoleafPairing, TuyaDevice};
        let mut hue = bulb(1);
        hue.device_id = "hue:b1:3".into();
        hue.ip = "192.168.1.2".into();
        hue.kind = DeviceKind::Hue {
            username: String::new(),
            light: "3".into(),
            cert: String::new(),
            clientkey: String::new(),
        };
        let mut tuya = bulb(2);
        tuya.device_id = "tuya:t1".into();
        tuya.kind = DeviceKind::Tuya {
            key: String::new(),
            version: "3.3".into(),
            dps: Default::default(),
        };
        let url = "io://2001-1234-5678/1";
        let shutter = cover(
            &format!("somfy:{url}"),
            "somfy:2001-1234-5678",
            CoverKind::Somfy { url: url.into() },
        );
        let bridge = |id: &str| HueBridge {
            id: id.into(),
            ip: "192.168.1.2".into(),
            username: format!("hue-secret-{id}"),
            cert: "c1".repeat(32),
            clientkey: "hue-secret-key".into(),
        };
        let pairings = Pairings {
            hue: vec![bridge("b1"), bridge("other")],
            nanoleaf: vec![NanoleafPairing {
                id: "other".into(),
                ip: "192.168.1.3".into(),
                token: "nano-secret".into(),
            }],
            tuya: vec![TuyaDevice {
                id: "t1".into(),
                name: "Lampe".into(),
                key: "tuya-secret".into(),
                product: String::new(),
                dps: Default::default(),
            }],
            covers: vec![CoverHub {
                family: Family::Somfy,
                id: "somfy:2001-1234-5678".into(),
                name: "TaHoma".into(),
                ip: "192.168.1.40".into(),
                port: 8443,
                credential: "somfy-secret".into(),
                cert: "c1".repeat(32),
            }],
            tuya_covers: Vec::new(),
        };
        let gift = Gift {
            bulbs: vec![hue, tuya, bulb(3)],
            covers: vec![shutter],
        };
        (gift, pairings)
    }

    /// `b` made visible and seen by `a`, with the code `a` shows for it.
    fn met(t0: Instant) -> (Inner, Inner, String) {
        let (mut a, mut b) = pair();
        b.set_visible(true, t0);
        relay(&mut b, addr(2), &mut a, addr(1), t0);
        let code = a.status(t0).visible[0].code.clone();
        assert_eq!(code, b.status(t0).code, "both screens show the same");
        assert_eq!(code.len(), 9);
        (a, b, code)
    }

    #[test]
    fn credentials_go_sealed_with_what_they_open_and_nothing_else() {
        let t0 = Instant::now();
        let (mut a, mut b, code) = met(t0);
        let (gift, all) = furnished();
        let sent = share_keys::of_gift(all, &gift);
        assert_eq!(sent.hue.len(), 1);
        assert!(sent.nanoleaf.is_empty());
        a.send("b", &code, gift.clone(), &sent, "g1".into(), t0)
            .unwrap();
        for (_, bytes) in a.outgoing(t0) {
            let wire = String::from_utf8_lossy(&bytes);
            assert!(!wire.contains("secret") && !wire.contains("c1c1"), "{wire}");
            b.hear(&bytes, addr(1), t0);
        }
        let offer = b.status(t0).offers.remove(0);
        // The window is told what works, never with what.
        assert!(!format!("{offer:?}").contains("secret"));
        let ids = ["hue:b1:3", "tuya:t1", "somfy:io://2001-1234-5678/1"];
        assert!(ids.iter().all(|id| offer.opened.iter().any(|o| o == id)));
        assert_eq!(b.answer("g1", true, t0).unwrap(), (gift, sent));
    }

    #[test]
    fn a_refused_offer_leaves_no_credential() {
        let t0 = Instant::now();
        let (mut a, mut b, code) = met(t0);
        let (gift, all) = furnished();
        a.send("b", &code, gift, &all, "g1".into(), t0).unwrap();
        relay(&mut a, addr(1), &mut b, addr(2), t0);
        assert_eq!(b.answer("g1", false, t0).unwrap(), Default::default());
        assert!(b.offers.is_empty());
    }

    #[test]
    fn another_computer_under_the_same_name_gets_nothing() {
        let t0 = Instant::now();
        let (mut a, _, code) = met(t0);
        // Same instance id, same name, its own key: another code shows, and
        // what was about to go to the first one does not go to it.
        let mut fake = Inner::new("b".into(), "PC-B".into());
        fake.set_visible(true, t0);
        relay(&mut fake, addr(66), &mut a, addr(1), t0);
        assert_ne!(a.status(t0).visible[0].code, code);
        let (gift, all) = furnished();
        let e = a.send("b", &code, gift, &all, "g1".into(), t0);
        assert_eq!(e.err().map(|e| e.code), Some("share_gone"));
        assert!(a.outgoing(t0).is_empty());
    }

    #[test]
    fn a_new_code_each_time_a_computer_becomes_visible() {
        let t0 = Instant::now();
        let (_, mut b, code) = met(t0);
        // Asked for longer, it stays the same: the other may be reading it.
        b.set_visible(true, t0);
        assert_eq!(b.status(t0).code, code);
        b.set_visible(false, t0);
        assert_eq!(b.status(t0).code, "");
        b.set_visible(true, t0);
        assert_ne!(b.status(t0).code, code);
    }

    /// An older Lueur beats without a key: it is offered the rest.
    #[test]
    fn an_older_lueur_is_sent_no_credential() {
        let t0 = Instant::now();
        let (mut a, _) = pair();
        a.hear(
            br#"{"share":1,"id":"b","say":"visible","host":"PC-B"}"#,
            addr(2),
            t0,
        );
        assert_eq!(a.status(t0).visible[0].code, "");
        let (gift, all) = furnished();
        a.send("b", "", gift, &all, "g1".into(), t0).unwrap();
        let (_, bytes) = a.outgoing(t0).remove(0);
        let wire = String::from_utf8(bytes).unwrap();
        assert!(!wire.contains("secret") && !wire.contains("keys"), "{wire}");
    }

    /// What a forged offer carries is held to what it offers, on the network.
    #[test]
    fn credentials_not_fit_to_keep_are_left_out() {
        let (gift, all) = furnished();
        let mut away = all.clone();
        away.covers[0].ip = "8.8.8.8".into();
        away.hue[0].ip = "8.8.8.8".into();
        away.tuya[0].key = "k".repeat(5000);
        assert_eq!(share_keys::of_gift(away, &gift), Pairings::default());
        let mut empty = all;
        empty.covers[0].credential.clear();
        empty.hue[0].cert = "not a pin".into();
        let kept = share_keys::of_gift(empty, &gift);
        assert!(kept.covers.is_empty() && kept.hue.is_empty());
        assert_eq!(kept.tuya.len(), 1);
    }

    /// The whole way, between two computers: what is accepted is paired, and
    /// what was paired there before is left as it was.
    #[test]
    fn an_accepted_offer_is_paired_here() {
        let dir = tempfile::tempdir().unwrap();
        let shell = Shell::load(dir.path().join("there"));
        let now = Instant::now();
        let (gift, all) = furnished();
        let mut mine = all.tuya.clone();
        mine[0].key = "mine".into();
        shell.lock_config().unwrap().pairings.tuya = mine.clone();
        let mut a = Inner::new("a".into(), "PC-A".into());
        set_visible(&shell, true).unwrap();
        for (_, bytes) in shell.share.outgoing() {
            a.hear(&bytes, addr(2), now);
        }
        let to = a.status(now).visible.remove(0);
        a.send(&to.id, &to.code, gift.clone(), &all, "g1".into(), now)
            .unwrap();
        for (_, bytes) in a.outgoing(now) {
            shell.share.hear(&bytes, addr(1));
        }
        assert_eq!(answer(&shell, "g1", true).unwrap(), gift);
        let again = Shell::load(dir.path().join("there"));
        let kept = again.lock_config().unwrap().pairings.clone();
        assert_eq!(kept.covers, all.covers);
        assert_eq!(kept.hue, all.hue[..1]);
        assert_eq!(kept.tuya, mine);
    }
}
