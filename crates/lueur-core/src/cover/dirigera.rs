//! IKEA's FYRTUR, KADRILJ, PRAKTLYSING and TREDANSEN blinds, through the
//! DIRIGERA hub.
//!
//! The hub's certificate is its own, so it is pinned the first time it is
//! seen, as a Hue bridge's is. It then grants a token to whoever asks while
//! the button on it is pressed.

use super::{
    Cover, CoverCommand, CoverHub, CoverKind, CoverState, Family, Pairing, Seen, TIMEOUT, flip,
    invalid, json, percent, safe, text, to_base64url,
};
use crate::device::common;
use crate::device::http::{self, Trust};
use crate::device::hue::{parse_pin, pin_hex};
use crate::device::mdns;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{Value, json};
use std::io;
use std::time::Duration;

const PORT: u16 = 8443;
pub const ID_PREFIX: &str = "dirigera:";

pub(super) fn browse(timeout: Duration) -> io::Result<Vec<CoverHub>> {
    Ok(mdns::browse("_ihsp._tcp.local", timeout)?
        .into_iter()
        .filter_map(|i| {
            let id = i.txt.get("uuid").cloned().unwrap_or(i.name);
            safe(&id).ok()?;
            Some(CoverHub::heard(
                Family::Dirigera,
                format!("{ID_PREFIX}{id}"),
                "DIRIGERA".into(),
                i.ip,
                if i.port == 0 { PORT } else { i.port },
            ))
        })
        .collect())
}

/// A pairing under way: what the hub handed out to be exchanged for a token
/// once its button is pressed.
#[derive(Clone)]
pub struct Challenge {
    cert: [u8; 32],
    code: String,
    verifier: String,
}

/// Ask the hub `found` for a pairing. Nothing secret is sent.
pub fn begin(found: &CoverHub, known: Option<&CoverHub>) -> io::Result<Challenge> {
    debug_assert_eq!(found.family.pairing(), Pairing::Button);
    common::ipv4(&found.ip)?;
    let mut random = [0u8; 48];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| io::Error::other("no randomness"))?;
    let verifier = to_base64url(&random);
    let path = format!(
        "/v1/oauth/authorize?audience=homesmart.local&response_type=code\
         &code_challenge={}&code_challenge_method=S256",
        to_base64url(&http::fingerprint(verifier.as_bytes()))
    );
    let (response, der) = http::learn(&found.ip, found.port, &path, TIMEOUT)?;
    let cert = http::fingerprint(&der);
    if known.is_some_and(|k| !k.cert.is_empty() && k.cert != pin_hex(&cert)) {
        return Err(super::changed());
    }
    let code = text_of(&json(&super::checked(response, &[])?)?, "code")?;
    Ok(Challenge {
        cert,
        code,
        verifier,
    })
}

/// Exchange `challenge` for a token. Fails with `WouldBlock` until the
/// button on the hub is pressed.
pub fn finish(found: &CoverHub, challenge: &Challenge) -> io::Result<CoverHub> {
    common::ipv4(&found.ip)?;
    let body = format!(
        "code={}&name=Lueur&grant_type=authorization_code&code_verifier={}",
        form(&challenge.code),
        challenge.verifier
    );
    let response = http::request_headed(
        Trust::Pinned(challenge.cert),
        "POST",
        &found.ip,
        found.port,
        "/v1/oauth/token",
        Some(&body),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        TIMEOUT,
    )?;
    if matches!(response.status, 400 | 401 | 403) {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "press the button on the hub",
        ));
    }
    let token = text_of(&json(&super::checked(response, &[])?)?, "access_token")?;
    Ok(CoverHub {
        credential: token,
        cert: pin_hex(&challenge.cert),
        ..found.clone()
    })
}

/// A credential in the hub's answer, whole and checked.
fn text_of(v: &Value, key: &str) -> io::Result<String> {
    let s = v
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("the hub granted nothing"))?;
    safe(s).map(str::to_string)
}

/// `s` for a form body.
fn form(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
        out
    })
}

pub(super) fn read(hub: &CoverHub) -> io::Result<Vec<Seen>> {
    let devices = json(&hub.pinned("GET", "/v1/devices", None, &[])?)?;
    Ok(devices
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| device(hub, d))
        .collect())
}

fn device(hub: &CoverHub, d: &Value) -> Option<Seen> {
    if text(d, "deviceType") != "blinds" && text(d, "type") != "blinds" {
        return None;
    }
    let id = text(d, "id");
    safe(&id).ok()?;
    let a = d.get("attributes")?;
    let state = text(a, "blindsState");
    Some(Seen {
        cover: Cover {
            id: format!("{ID_PREFIX}{id}"),
            hub: hub.id.clone(),
            name: text(a, "customName"),
            model: text(a, "model"),
            ip: hub.ip.clone(),
            port: hub.port,
            kind: CoverKind::Dirigera { device: id },
            positionable: true,
            favorite: None,
        },
        state: CoverState {
            // The hub keeps a blind's last level while it is out of reach.
            position: a
                .get("blindsCurrentLevel")
                .filter(|_| d.get("isReachable").and_then(Value::as_bool) != Some(false))
                .and_then(percent)
                .map(flip),
            moving: !state.is_empty() && state != "stopped",
            preset: None,
        },
    })
}

pub(super) fn send(hub: &CoverHub, cover: &Cover, command: CoverCommand) -> io::Result<()> {
    let CoverKind::Dirigera { device } = &cover.kind else {
        return Err(invalid("not a DIRIGERA blind"));
    };
    debug_assert!(parse_pin(&hub.cert).is_some());
    let path = format!("/v1/devices/{}", safe(device)?);
    hub.pinned("PATCH", &path, Some(&patch(command)?), &[])
        .map(drop)
}

fn patch(command: CoverCommand) -> io::Result<Value> {
    let to = |open: u8| json!([{ "attributes": { "blindsTargetLevel": flip(open) } }]);
    Ok(match command {
        CoverCommand::Open => to(100),
        CoverCommand::Close => to(0),
        CoverCommand::Position(p) => to(p),
        CoverCommand::Stop => json!([{ "attributes": { "blindsState": "stopped" } }]),
        CoverCommand::Favorite | CoverCommand::KeepFavorite(_) => return Err(super::no_preset()),
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::hub;
    use super::*;

    #[test]
    fn a_blind_is_read_with_its_level_turned_over() {
        let h = hub(Family::Dirigera, "dirigera:1", "192.168.1.4");
        let mut d = json!({
            "id": "1a2b_1", "type": "blinds", "deviceType": "blinds", "isReachable": true,
            "attributes": { "customName": "Store bureau", "model": "FYRTUR block-out roller blind",
                "blindsTargetLevel": 25, "blindsCurrentLevel": 25, "blindsState": "stopped" }
        });
        let seen = device(&h, &d).unwrap();
        assert_eq!(seen.cover.name, "Store bureau");
        assert_eq!(
            seen.state,
            CoverState {
                position: Some(75),
                moving: false,
                preset: None,
            }
        );
        d["isReachable"] = json!(false);
        assert_eq!(device(&h, &d).unwrap().state.position, None);
        d["deviceType"] = json!("light");
        d["type"] = json!("light");
        assert!(device(&h, &d).is_none());
    }

    #[test]
    fn levels_are_sent_as_closing() {
        assert_eq!(
            patch(CoverCommand::Position(80)).unwrap(),
            json!([{ "attributes": { "blindsTargetLevel": 20 } }])
        );
        assert_eq!(
            patch(CoverCommand::Open).unwrap(),
            json!([{ "attributes": { "blindsTargetLevel": 0 } }])
        );
        assert_eq!(
            patch(CoverCommand::Stop).unwrap(),
            json!([{ "attributes": { "blindsState": "stopped" } }])
        );
    }

    #[test]
    fn a_form_value_cannot_add_a_field() {
        assert_eq!(form("ab-1&name=x"), "ab-1%26name%3Dx");
    }
}
