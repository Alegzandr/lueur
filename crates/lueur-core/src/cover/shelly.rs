//! Shelly relays wired to a shutter motor (2PM, Pro 2PM, 2.5 and the like,
//! in cover mode), over their local HTTP API.
//!
//! No key is involved. A Shelly locked with a password answers 401 to
//! everything but its name, so it is not listed.
//!
//! Protocol: <https://shelly-api-docs.shelly.cloud/>

use super::{
    Cover, CoverCommand, CoverHub, CoverKind, CoverState, Family, Seen, invalid, json, percent,
    text,
};
use crate::device::common;
use crate::device::mdns;
use serde_json::Value;
use std::io;
use std::time::Duration;

pub const ID_PREFIX: &str = "shelly:";
const PORT: u16 = 80;

pub(super) fn browse(timeout: Duration) -> io::Result<Vec<CoverHub>> {
    // The first generation only announces itself as a web server.
    let (old, new) = std::thread::scope(|scope| {
        let old = scope.spawn(|| mdns::browse("_http._tcp.local", timeout));
        let new = mdns::browse("_shelly._tcp.local", timeout);
        (old.join().unwrap_or_else(|_| Ok(Vec::new())), new)
    });
    let mut heard = new?;
    heard.extend(old?);
    heard.retain(|i| i.name.to_ascii_lowercase().starts_with("shelly"));
    heard.sort_by(|a, b| a.ip.cmp(&b.ip));
    heard.dedup_by(|a, b| a.ip == b.ip);
    Ok(heard
        .into_iter()
        .filter(|i| common::ipv4(&i.ip).is_ok())
        .map(|i| {
            // The name ends with the MAC address; the device says the whole
            // of it when it is read.
            CoverHub::heard(
                Family::Shelly,
                format!("{ID_PREFIX}{}", i.name.to_ascii_lowercase()),
                i.name,
                i.ip,
                PORT,
            )
        })
        .collect())
}

pub(super) fn read(hub: &CoverHub) -> io::Result<Vec<Seen>> {
    let info = json(&hub.clear("GET", "/shelly", None)?)?;
    if info.get("gen").and_then(Value::as_u64).unwrap_or(1) >= 2 {
        let status = json(&hub.clear("GET", "/rpc/Shelly.GetStatus", None)?)?;
        if covers_in(&status).next().is_none() {
            return Ok(Vec::new());
        }
        let config = json(&hub.clear("GET", "/rpc/Shelly.GetConfig", None)?)?;
        return Ok(current(hub, &info, &config, &status));
    }
    let settings = json(&hub.clear("GET", "/settings", None)?)?;
    if text(&settings, "mode") != "roller" {
        return Ok(Vec::new());
    }
    let status = json(&hub.clear("GET", "/status", None)?)?;
    Ok(first(hub, &info, &settings, &status))
}

/// The device's id: its MAC address, whatever the generation.
fn mac(info: &Value) -> Option<String> {
    let mac: String = text(info, "mac")
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_lowercase();
    (mac.len() == 12).then_some(mac)
}

/// The channels in cover mode of a second generation status, by number.
fn covers_in(status: &Value) -> impl Iterator<Item = (u8, &Value)> {
    status
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.strip_prefix("cover:")?.parse().ok()?, v)))
}

fn seen(
    hub: &CoverHub,
    mac: &str,
    (channel, generation): (u8, u8),
    (name, model): (String, String),
    positionable: bool,
    state: CoverState,
) -> Seen {
    Seen {
        cover: Cover {
            id: format!("{ID_PREFIX}{mac}:{channel}"),
            hub: format!("{ID_PREFIX}{mac}"),
            name,
            model,
            ip: hub.ip.clone(),
            port: hub.port,
            kind: CoverKind::Shelly {
                channel,
                generation,
            },
            positionable,
            favorite: None,
        },
        state,
    }
}

/// The covers of a second generation device, or a later one.
fn current(hub: &CoverHub, info: &Value, config: &Value, status: &Value) -> Vec<Seen> {
    let Some(mac) = mac(info) else {
        return Vec::new();
    };
    covers_in(status)
        .map(|(channel, s)| {
            // The channel's own name, else the device's.
            let mut name = config
                .get(format!("cover:{channel}"))
                .map(|c| text(c, "name"))
                .unwrap_or_default();
            if name.is_empty() {
                name = text(info, "name");
            }
            let position = s.get("current_pos").and_then(percent).or_else(|| {
                match text(s, "state").as_str() {
                    "open" => Some(100),
                    "closed" => Some(0),
                    _ => None,
                }
            });
            seen(
                hub,
                &mac,
                (channel, 2),
                (name, text(info, "app")),
                s.get("pos_control").and_then(Value::as_bool) == Some(true),
                CoverState {
                    position,
                    moving: matches!(text(s, "state").as_str(), "opening" | "closing"),
                    preset: None,
                },
            )
        })
        .collect()
}

/// The covers of a first generation device.
fn first(hub: &CoverHub, info: &Value, settings: &Value, status: &Value) -> Vec<Seen> {
    let Some(mac) = mac(info) else {
        return Vec::new();
    };
    status
        .get("rollers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .take(8)
        .map(|(i, r)| {
            let calibrated = r.get("positioning").and_then(Value::as_bool) == Some(true);
            seen(
                hub,
                &mac,
                (i as u8, 1),
                (text(settings, "name"), text(info, "type")),
                calibrated,
                CoverState {
                    // Before calibration the position is a guess.
                    position: r
                        .get("current_pos")
                        .filter(|_| calibrated)
                        .and_then(percent),
                    moving: matches!(text(r, "state").as_str(), "open" | "close"),
                    preset: None,
                },
            )
        })
        .collect()
}

pub(super) fn send(hub: &CoverHub, cover: &Cover, command: CoverCommand) -> io::Result<()> {
    hub.clear("GET", &path(cover, command)?, None).map(drop)
}

fn path(cover: &Cover, command: CoverCommand) -> io::Result<String> {
    let CoverKind::Shelly {
        channel,
        generation,
    } = cover.kind
    else {
        return Err(invalid("not a Shelly"));
    };
    Ok(if generation >= 2 {
        match command {
            CoverCommand::Open => format!("/rpc/Cover.Open?id={channel}"),
            CoverCommand::Close => format!("/rpc/Cover.Close?id={channel}"),
            CoverCommand::Stop => format!("/rpc/Cover.Stop?id={channel}"),
            CoverCommand::Position(p) => {
                format!("/rpc/Cover.GoToPosition?id={channel}&pos={p}")
            }
            CoverCommand::Favorite | CoverCommand::KeepFavorite(_) => {
                return Err(super::no_preset());
            }
        }
    } else {
        match command {
            CoverCommand::Open => format!("/roller/{channel}?go=open"),
            CoverCommand::Close => format!("/roller/{channel}?go=close"),
            CoverCommand::Stop => format!("/roller/{channel}?go=stop"),
            CoverCommand::Position(p) => {
                format!("/roller/{channel}?go=to_pos&roller_pos={p}")
            }
            CoverCommand::Favorite | CoverCommand::KeepFavorite(_) => {
                return Err(super::no_preset());
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{cover, hub};
    use super::*;
    use serde_json::json;

    #[test]
    fn a_current_shelly_lists_its_covers() {
        let h = hub(Family::Shelly, "shelly:shellyplus2pm-a", "192.168.1.3");
        let info = json!({ "id": "shellyplus2pm-a8032ab12345", "mac": "A8032AB12345",
                           "gen": 2, "app": "Plus2PM", "name": "Chambre" });
        let config = json!({ "cover:0": { "id": 0, "name": null } });
        let status = json!({ "cover:0": { "id": 0, "state": "opening",
            "current_pos": 42, "pos_control": true }, "switch:0": {} });
        let found = current(&h, &info, &config, &status);
        assert_eq!(found.len(), 1);
        let c = &found[0].cover;
        assert_eq!(
            (c.id.as_str(), c.name.as_str()),
            ("shelly:a8032ab12345:0", "Chambre")
        );
        assert!(c.positionable);
        assert_eq!(
            found[0].state,
            CoverState {
                position: Some(42),
                moving: true,
                preset: None,
            }
        );
    }

    #[test]
    fn a_first_generation_shelly_says_where_it_is_once_calibrated() {
        let h = hub(Family::Shelly, "shelly:shellyswitch25-a", "192.168.1.3");
        let info = json!({ "type": "SHSW-25", "mac": "A8032AB12345", "auth": false });
        let settings = json!({ "mode": "roller", "name": "Volet cuisine" });
        let mut status = json!({ "rollers": [
            { "state": "stop", "current_pos": 80, "positioning": true }] });
        let found = first(&h, &info, &settings, &status);
        assert_eq!(found[0].state.position, Some(80));
        assert!(found[0].cover.positionable);
        status["rollers"][0]["positioning"] = json!(false);
        let found = first(&h, &info, &settings, &status);
        assert_eq!(found[0].state.position, None);
        assert!(!found[0].cover.positionable);
    }

    #[test]
    fn each_generation_has_its_own_paths() {
        let on = |generation| {
            cover(
                CoverKind::Shelly {
                    channel: 1,
                    generation,
                },
                true,
            )
        };
        let to = |g, c| path(&on(g), c).unwrap();
        assert_eq!(to(2, CoverCommand::Stop), "/rpc/Cover.Stop?id=1");
        assert_eq!(
            to(3, CoverCommand::Position(50)),
            "/rpc/Cover.GoToPosition?id=1&pos=50"
        );
        assert_eq!(to(1, CoverCommand::Close), "/roller/1?go=close");
        assert_eq!(
            to(1, CoverCommand::Position(5)),
            "/roller/1?go=to_pos&roller_pos=5"
        );
    }
}
