//! Motorised shades behind a Bond Bridge, which speaks to the radio motors
//! of dozens of makers (Rollease Acmeda, Dooya, Bali, Somfy RTS and others).
//!
//! Its API is plain HTTP, so its token only ever goes to the address it was
//! granted at. The bridge hands that token to anyone who asks in the ten
//! minutes after it is plugged in, which is how it is paired.
//!
//! Protocol: <https://docs-local.appbond.com/>

use super::{
    Cover, CoverCommand, CoverHub, CoverKind, CoverState, Family, Preset, Seen, TIMEOUT, checked,
    flip, invalid, json, percent, safe, text,
};
use crate::device::common;
use crate::device::http::{self, Response, Trust};
use crate::device::mdns;
use serde_json::{Value, json};
use std::io;
use std::time::Duration;

const PORT: u16 = 80;
pub const ID_PREFIX: &str = "bond:";

pub(super) fn browse(timeout: Duration) -> io::Result<Vec<CoverHub>> {
    Ok(mdns::browse("_bond._tcp.local", timeout)?
        .into_iter()
        .filter(|i| safe(&i.name).is_ok())
        .map(|i| {
            CoverHub::heard(
                Family::Bond,
                format!("{ID_PREFIX}{}", i.name),
                format!("Bond {}", i.name),
                i.ip,
                if i.port == 0 { PORT } else { i.port },
            )
        })
        .collect())
}

/// Ask the bridge `found` for its token. Fails with `WouldBlock` while it
/// keeps it locked.
pub fn pair(found: &CoverHub) -> io::Result<CoverHub> {
    common::ipv4(&found.ip)?;
    let token = token_in(&json(&found.clear("GET", "/v2/token", None)?)?)?;
    Ok(CoverHub {
        credential: token,
        ..found.clone()
    })
}

fn token_in(v: &Value) -> io::Result<String> {
    match v.get("token").and_then(Value::as_str) {
        Some(token) => safe(token).map(str::to_string),
        None => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "unplug the bridge and plug it back in",
        )),
    }
}

fn call(hub: &CoverHub, method: &str, path: &str, body: Option<&Value>) -> io::Result<Response> {
    let response = http::request_headed(
        Trust::Clear,
        method,
        &hub.ip,
        hub.port,
        path,
        body.map(Value::to_string).as_deref(),
        &[("BOND-Token", safe(&hub.credential)?)],
        TIMEOUT,
    )?;
    checked(response, &[])
}

pub(super) fn read(hub: &CoverHub) -> io::Result<Vec<Seen>> {
    let list = json(&call(hub, "GET", "/v2/devices", None)?)?;
    let mut out = Vec::new();
    for id in ids(&list) {
        let info = json(&call(hub, "GET", &format!("/v2/devices/{id}"), None)?)?;
        if text(&info, "type") != "MS" {
            continue;
        }
        let state = json(&call(hub, "GET", &format!("/v2/devices/{id}/state"), None)?)?;
        out.push(shade(hub, id, &info, &state));
    }
    Ok(out)
}

/// The devices a list names, one key each. Keys with an underscore are the
/// bridge's own.
fn ids(list: &Value) -> Vec<&str> {
    list.as_object()
        .into_iter()
        .flatten()
        .map(|(k, _)| k.as_str())
        .filter(|k| !k.starts_with('_') && safe(k).is_ok())
        .take(super::MAX_PER_HUB)
        .collect()
}

fn shade(hub: &CoverHub, id: &str, info: &Value, state: &Value) -> Seen {
    let takes = |name: &str| {
        info.get("actions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|a| a.as_str() == Some(name))
    };
    let positionable = takes("SetPosition");
    // The bridge only sends: what it reports is what it last asked for.
    let position = state
        .get("position")
        .filter(|_| positionable)
        .and_then(percent)
        .map(flip)
        .or_else(|| match state.get("open").and_then(Value::as_u64)? {
            0 => Some(0),
            _ => Some(100),
        });
    Seen {
        cover: Cover {
            id: format!("{}:{id}", hub.id),
            hub: hub.id.clone(),
            name: text(info, "name"),
            model: text(info, "template"),
            ip: hub.ip.clone(),
            port: hub.port,
            kind: CoverKind::Bond { device: id.into() },
            positionable,
            favorite: None,
        },
        state: CoverState {
            position,
            moving: false,
            // Recorded with the shade's own remote.
            preset: takes("Preset").then(Preset::default),
        },
    }
}

pub(super) fn send(hub: &CoverHub, cover: &Cover, command: CoverCommand) -> io::Result<()> {
    let CoverKind::Bond { device } = &cover.kind else {
        return Err(invalid("not a Bond shade"));
    };
    let (name, body) = action(command)?;
    let path = format!("/v2/devices/{}/actions/{name}", safe(device)?);
    call(hub, "PUT", &path, Some(&body)).map(drop)
}

fn action(command: CoverCommand) -> io::Result<(&'static str, Value)> {
    Ok(match command {
        CoverCommand::Open => ("Open", json!({})),
        CoverCommand::Close => ("Close", json!({})),
        CoverCommand::Stop => ("Hold", json!({})),
        CoverCommand::Position(p) => ("SetPosition", json!({ "argument": flip(p) })),
        CoverCommand::Favorite => ("Preset", json!({})),
        CoverCommand::KeepFavorite(_) => return Err(super::no_preset()),
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::hub;
    use super::*;

    #[test]
    fn the_token_is_given_once_the_bridge_unlocks() {
        assert_eq!(
            token_in(&json!({ "locked": 1 })).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(
            token_in(&json!({ "locked": 0, "token": "abc123" })).unwrap(),
            "abc123"
        );
        assert!(token_in(&json!({ "token": "a\r\nb" })).is_err());
    }

    #[test]
    fn shades_are_listed_with_their_position_turned_over() {
        let list = json!({ "_": "7f", "__": "x", "aabb": { "_": "9" } });
        assert_eq!(ids(&list), ["aabb"]);
        let h = hub(Family::Bond, "bond:ZZBL1", "192.168.1.6");
        let info = json!({ "name": "Store", "type": "MS", "template": "A1",
            "actions": ["Open", "Close", "Hold", "SetPosition"] });
        let seen = shade(&h, "aabb", &info, &json!({ "open": 1, "position": 30 }));
        assert_eq!(seen.cover.id, "bond:ZZBL1:aabb");
        assert!(seen.cover.positionable);
        assert_eq!(seen.state.position, Some(70));
        let plain = json!({ "name": "Store", "type": "MS", "actions": ["Open", "Close"] });
        let seen = shade(&h, "aabb", &plain, &json!({ "open": 0 }));
        assert!(!seen.cover.positionable);
        assert_eq!(seen.state.position, Some(0));
        assert_eq!(seen.state.preset, None);
        let preset = json!({ "name": "Store", "type": "MS", "actions": ["Open", "Preset"] });
        let seen = shade(&h, "aabb", &preset, &json!({ "open": 0 }));
        assert_eq!(seen.state.preset, Some(Preset::default()));
    }

    #[test]
    fn stopping_is_holding() {
        assert_eq!(action(CoverCommand::Stop).unwrap().0, "Hold");
        assert_eq!(
            action(CoverCommand::Position(10)).unwrap(),
            ("SetPosition", json!({ "argument": 90 }))
        );
    }
}
