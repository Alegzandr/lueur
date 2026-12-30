//! The credentials that go with bulbs and curtains sent to another computer.
//!
//! What is sent works there at once: the Hue username, the TaHoma token or
//! the Smart Life key of each thing sent goes with it, and nothing else this
//! computer holds. The rest of an offer crosses the network in the clear, so
//! these are sealed for the one computer they are meant for.
//!
//! A computer that makes itself visible draws a key pair for as long as it
//! stays so, and beats its public half. The sender draws one of its own for
//! each offer, and both sides reach the same AES-256-GCM key from them
//! (X25519, then HMAC-SHA256 over the two public halves). Whoever listens
//! learns nothing.
//!
//! Anything on the network can beat under another computer's name, with a key
//! of its own. So both screens show the same [`code`], drawn from the public
//! key: eight characters, 40 bits, more than can be searched for in the ten
//! minutes a computer stays visible.

use crate::secrets;
use crate::share::{Gift, SharedBulb};
use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD as BASE64;
use hmac::{Hmac, Mac};
use lueur_core::cover::Cover;
use lueur_core::cover::tuya as tuya_cover;
use lueur_core::device::common::is_lan;
use lueur_core::device::{Pairings, hue, nanoleaf, tuya};
use sha2::{Digest, Sha256};
use std::net::Ipv4Addr;
use x25519_dalek::{PublicKey, StaticSecret};

/// The longest id, address, username, token or key read, in bytes. The
/// longest known, a DIRIGERA token, is under a thousand.
const MAX_FIELD: usize = 2048;
/// The characters of a code: no letter that reads as a digit or another.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The key pair of a computer that is visible.
pub struct KeyPair(StaticSecret);

impl KeyPair {
    /// None when the system gives no randomness: offers then come without
    /// credentials.
    pub fn new() -> Option<Self> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).ok()?;
        Some(KeyPair(StaticSecret::from(bytes)))
    }

    /// The public half, as it is beaten on the network.
    pub fn public(&self) -> String {
        BASE64.encode(PublicKey::from(&self.0).as_bytes())
    }

    /// What `sealed` holds, if it was sealed for this pair and `context`.
    pub fn open(&self, sealed: &str, context: &str) -> Option<Pairings> {
        let bytes = BASE64.decode(sealed).ok()?;
        let (theirs, body) = bytes.split_at_checked(32)?;
        let theirs = PublicKey::from(<[u8; 32]>::try_from(theirs).ok()?);
        let cipher = cipher(&self.0, &theirs, &theirs, &PublicKey::from(&self.0))?;
        let payload = Payload {
            msg: body,
            aad: context.as_bytes(),
        };
        let plain = cipher.decrypt(&Default::default(), payload).ok()?;
        serde_json::from_slice(&plain).ok()
    }
}

/// A public key as it was heard, or none when it is not one.
fn read_public(key: &str) -> Option<PublicKey> {
    let bytes: [u8; 32] = BASE64.decode(key).ok()?.try_into().ok()?;
    Some(PublicKey::from(bytes))
}

/// The code of the public key `key`, shown on both screens, or nothing when
/// it is not a key.
pub fn code(key: &str) -> String {
    let Some(public) = read_public(key) else {
        return String::new();
    };
    let digest = Sha256::new()
        .chain_update(b"lueur share code")
        .chain_update(public.as_bytes())
        .finalize();
    let bits = digest[..5].iter().fold(0u64, |n, b| n << 8 | u64::from(*b));
    let letter = |i: u32| char::from(ALPHABET[(bits >> (35 - 5 * i) & 31) as usize]);
    let half = |from: u32| (from..from + 4).map(letter).collect::<String>();
    format!("{}-{}", half(0), half(4))
}

/// The cipher the two sides share. Its key serves one offer only, the
/// sender's pair being drawn for it, so the nonce can stay the same.
fn cipher(
    mine: &StaticSecret,
    theirs: &PublicKey,
    sender: &PublicKey,
    receiver: &PublicKey,
) -> Option<Aes256Gcm> {
    let shared = mine.diffie_hellman(theirs);
    // A public key made so that the result is known to all.
    if !shared.was_contributory() {
        return None;
    }
    let mut mac = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(shared.as_bytes()).ok()?;
    mac.update(b"lueur share keys 1");
    mac.update(sender.as_bytes());
    mac.update(receiver.as_bytes());
    Aes256Gcm::new_from_slice(&mac.finalize().into_bytes()).ok()
}

/// Seal `pairings` for the computer whose public key is `key`. `context` says
/// which offer it goes with, so it opens with no other.
pub fn seal(key: &str, context: &str, pairings: &Pairings) -> Option<String> {
    let theirs = read_public(key)?;
    let KeyPair(mine) = KeyPair::new()?;
    let public = PublicKey::from(&mine);
    let plain = serde_json::to_vec(pairings).ok()?;
    let payload = Payload {
        msg: &plain,
        aad: context.as_bytes(),
    };
    let body = cipher(&mine, &theirs, &public, &theirs)?
        .encrypt(&Default::default(), payload)
        .ok()?;
    Some(BASE64.encode([public.as_bytes().as_slice(), &body].concat()))
}

fn hue_bridge(bulb: &SharedBulb) -> Option<&str> {
    bulb.device_id
        .strip_prefix(hue::ID_PREFIX)
        .and_then(|rest| rest.split(':').next())
}

/// What `pairings` holds for the things in `gift`, and nothing else, each fit
/// to keep: at a private address, no field empty that should not be, none too
/// long. Both sides go through this, one before it sends, the other with what
/// it is given.
pub fn of_gift(pairings: Pairings, gift: &Gift) -> Pairings {
    let lan = |ip: &str| ip.parse::<Ipv4Addr>().is_ok_and(is_lan);
    let may = |s: &str| s.len() <= MAX_FIELD && !s.chars().any(char::is_control);
    let must = |s: &str| !s.is_empty() && may(s);
    let pin = |s: &str| s.is_empty() || (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    let named = |prefix: &str, id: &str| {
        let ids = gift.bulbs.iter().map(|b| b.device_id.as_str());
        ids.filter_map(|d| d.strip_prefix(prefix)).any(|d| d == id)
    };
    let mut kept = pairings;
    kept.hue.retain(|h| {
        let sent = gift.bulbs.iter().any(|b| hue_bridge(b) == Some(&h.id));
        sent && lan(&h.ip) && must(&h.username) && may(&h.clientkey) && pin(&h.cert)
    });
    kept.nanoleaf
        .retain(|n| named(nanoleaf::ID_PREFIX, &n.id) && lan(&n.ip) && must(&n.token));
    kept.tuya.retain(|t| {
        named(tuya::ID_PREFIX, &t.id) && must(&t.key) && may(&t.name) && may(&t.product)
    });
    kept.covers.retain(|h| {
        let sent = gift
            .covers
            .iter()
            .any(|c| c.hub == h.id && c.kind.family() == h.family);
        sent && lan(&h.ip) && must(&h.credential) && may(&h.name) && pin(&h.cert)
    });
    kept.tuya_covers.retain(|t| {
        let sent = gift
            .covers
            .iter()
            .any(|c| c.id.strip_prefix(tuya_cover::ID_PREFIX) == Some(&t.id));
        sent && must(&t.key) && may(&t.name) && may(&t.product)
    });
    kept
}

/// The ids of the bulbs and curtains in `gift` that `pairings` opens.
pub fn opened(pairings: &Pairings, gift: &Gift) -> Vec<String> {
    let bulbs = gift.bulbs.iter().filter(|b| {
        let mut kind = b.kind.clone();
        secrets::restore(&b.device_id, &b.ip, &mut kind, pairings)
    });
    let cover = |c: &&Cover| {
        pairings.covers.iter().any(|h| h.id == c.hub)
            || pairings
                .tuya_covers
                .iter()
                .any(|t| c.id.strip_prefix(tuya_cover::ID_PREFIX) == Some(&t.id))
    };
    bulbs
        .map(|b| b.device_id.clone())
        .chain(gift.covers.iter().filter(cover).map(|c| c.id.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lueur_core::device::TuyaDevice;

    fn some() -> Pairings {
        Pairings {
            tuya: vec![TuyaDevice {
                id: "t1".into(),
                name: "lamp".into(),
                key: "tuya-secret".into(),
                product: String::new(),
                dps: Default::default(),
            }],
            ..Pairings::default()
        }
    }

    #[test]
    fn only_the_computer_it_is_for_opens_it() {
        let (b, other) = (KeyPair::new().unwrap(), KeyPair::new().unwrap());
        let sealed = seal(&b.public(), "a b g", &some()).unwrap();
        assert_eq!(b.open(&sealed, "a b g"), Some(some()));
        assert_eq!(b.open(&sealed, "a b other"), None);
        assert_eq!(other.open(&sealed, "a b g"), None);
        let plain = BASE64.decode(&sealed).unwrap();
        assert!(!plain.windows(6).any(|w| w == b"secret"));
        // Altered on the way, or not a seal at all.
        let mut bent = plain.clone();
        *bent.last_mut().unwrap() ^= 1;
        assert_eq!(b.open(&BASE64.encode(bent), "a b g"), None);
        for junk in ["", "é", "AAAA", &BASE64.encode([0u8; 40])] {
            assert_eq!(b.open(junk, "a b g"), None);
        }
        // Sealed twice, it never looks the same.
        assert_ne!(seal(&b.public(), "a b g", &some()), Some(sealed));
    }

    #[test]
    fn a_key_everybody_knows_the_end_of_is_refused() {
        assert_eq!(seal(&BASE64.encode([0u8; 32]), "c", &some()), None);
        assert_eq!(seal("not a key", "c", &some()), None);
    }

    #[test]
    fn a_code_tells_one_key_from_another() {
        let (a, b) = (KeyPair::new().unwrap(), KeyPair::new().unwrap());
        let shown = code(&a.public());
        assert_eq!(shown.len(), 9);
        assert_eq!(shown.as_bytes()[4], b'-');
        assert_eq!(shown, code(&a.public()));
        assert_ne!(shown, code(&b.public()));
        assert_eq!(code("junk"), "");
    }
}
