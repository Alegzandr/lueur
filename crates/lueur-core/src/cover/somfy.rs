//! Somfy TaHoma, TaHoma switch and Connexoon, through the local API of
//! their Developer Mode (Overkiz's, which every one of these boxes runs).
//!
//! The box answers on port 8443, with a certificate signed by an authority
//! of its maker's own. Lueur ships no copy of that one, so the certificate
//! is pinned the first time it is seen, as a Hue bridge's is. The token is
//! made in the TaHoma app and typed into Lueur; it only ever goes to that
//! certificate.
//!
//! Protocol: <https://github.com/Somfy-Developer/Somfy-TaHoma-Developer-Mode>

use super::{
    Cover, CoverCommand, CoverHub, CoverKind, CoverState, Family, Preset, Seen, TIMEOUT, flip,
    invalid, json, percent, text,
};
use crate::device::common;
use crate::device::http;
use crate::device::hue::pin_hex;
use crate::device::mdns;
use serde_json::{Value, json};
use std::io;
use std::time::Duration;

const PORT: u16 = 8443;
const BASE: &str = "/enduser-mobile-web/1/enduserAPI";
pub const ID_PREFIX: &str = "somfy:";

/// What Lueur moves, by the class the box gives a device. Awnings,
/// pergolas, windows, gates and garage doors are left out on purpose: a
/// "close all" must never reach them.
const CLASSES: [&str; 9] = [
    "RollerShutter",
    "AdjustableSlatsRollerShutter",
    "Shutter",
    "SwingingShutter",
    "Curtain",
    "Screen",
    "ExteriorScreen",
    "VenetianBlind",
    "ExteriorVenetianBlind",
];

pub(super) fn browse(timeout: Duration) -> io::Result<Vec<CoverHub>> {
    Ok(mdns::browse("_kizboxdev._tcp.local", timeout)?
        .into_iter()
        .filter_map(|i| {
            let pin = i.txt.get("gateway_pin").filter(|p| valid_pin(p))?;
            Some(CoverHub::heard(
                Family::Somfy,
                format!("{ID_PREFIX}{pin}"),
                format!("TaHoma {pin}"),
                i.ip,
                if i.port == 0 { PORT } else { i.port },
            ))
        })
        .collect())
}

/// `2001-1234-5678`, the number under the box.
fn valid_pin(pin: &str) -> bool {
    (4..=32).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// Pair with the box `found`, with the token the user made in the TaHoma
/// app. The box must be the one the token is for, and its certificate the
/// one `known` was paired with, if it was.
pub fn pair(found: &CoverHub, token: &str, known: Option<&CoverHub>) -> io::Result<CoverHub> {
    common::ipv4(&found.ip)?;
    let token = token.trim();
    super::safe(token)?;
    let (_, der) = http::learn(
        &found.ip,
        found.port,
        &format!("{BASE}/apiVersion"),
        TIMEOUT,
    )?;
    let hub = CoverHub {
        credential: token.to_string(),
        cert: pin_hex(&http::fingerprint(&der)),
        ..found.clone()
    };
    // A box reset to factory settings keeps its certificate, so another one
    // is another box.
    if known.is_some_and(|k| !k.cert.is_empty() && k.cert != hub.cert) {
        return Err(super::changed());
    }
    let gateways = json(&hub.pinned("GET", &format!("{BASE}/setup/gateways"), None, &[])?)?;
    if !names_gateway(&gateways, &hub.id) {
        return Err(invalid("the token is for another box"));
    }
    Ok(hub)
}

fn names_gateway(gateways: &Value, id: &str) -> bool {
    let pin = id.strip_prefix(ID_PREFIX).unwrap_or(id);
    gateways
        .as_array()
        .into_iter()
        .flatten()
        .any(|g| g.get("gatewayId").and_then(Value::as_str) == Some(pin))
}

pub(super) fn read(hub: &CoverHub) -> io::Result<Vec<Seen>> {
    let devices = json(&hub.pinned("GET", &format!("{BASE}/setup/devices"), None, &[])?)?;
    Ok(devices
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| device(hub, d))
        .collect())
}

fn device(hub: &CoverHub, d: &Value) -> Option<Seen> {
    let definition = d.get("definition")?;
    let class = definition.get("uiClass").and_then(Value::as_str)?;
    if !CLASSES.contains(&class) || d.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let takes = |name: &str| {
        definition
            .get("commands")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|c| c.get("commandName").and_then(Value::as_str) == Some(name))
    };
    if !takes("open") || !takes("close") {
        return None;
    }
    let url = d.get("deviceURL").and_then(Value::as_str)?.to_string();
    let state = |name: &str| {
        d.get("states")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|s| s.get("name").and_then(Value::as_str) == Some(name))
            .and_then(|s| s.get("value"))
    };
    let position = state("core:ClosureState")
        .and_then(percent)
        .map(flip)
        .or_else(|| match state("core:OpenClosedState")?.as_str()? {
            "open" => Some(100),
            "closed" => Some(0),
            _ => None,
        });
    let moving = state("core:MovingState")
        .is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"));
    // My, the favourite its remote brings back. A two-way motor says where it
    // is and lets it be set; a one-way one only goes there. Some boxes give
    // 105 for a motor that has none recorded: read as unknown.
    let preset = takes("my").then(|| Preset {
        position: state("core:Memorized1PositionState")
            .and_then(percent)
            .map(flip),
        settable: takes("setMemorized1Position"),
    });
    Some(Seen {
        cover: Cover {
            id: format!("{ID_PREFIX}{url}"),
            hub: hub.id.clone(),
            name: text(d, "label"),
            model: class.to_string(),
            ip: hub.ip.clone(),
            port: hub.port,
            positionable: takes("setClosure"),
            favorite: None,
            kind: CoverKind::Somfy { url },
        },
        state: CoverState {
            position,
            moving,
            preset,
        },
    })
}

pub(super) fn send(hub: &CoverHub, moves: &[(&Cover, CoverCommand)]) -> io::Result<()> {
    let body = scenario(moves);
    hub.pinned("POST", &format!("{BASE}/exec/apply"), Some(&body), &[])
        .map(drop)
}

/// One execution with every shutter that moves in it.
fn scenario(moves: &[(&Cover, CoverCommand)]) -> Value {
    let actions: Vec<Value> = moves
        .iter()
        .filter_map(|(cover, command)| {
            let CoverKind::Somfy { url } = &cover.kind else {
                return None;
            };
            let (name, parameters) = match command {
                CoverCommand::Open => ("open", json!([])),
                CoverCommand::Close => ("close", json!([])),
                CoverCommand::Stop => ("stop", json!([])),
                CoverCommand::Position(p) => ("setClosure", json!([flip(*p)])),
                CoverCommand::Favorite => ("my", json!([])),
                CoverCommand::KeepFavorite(p) => ("setMemorized1Position", json!([flip(*p)])),
            };
            Some(json!({
                "deviceURL": url,
                "commands": [{ "name": name, "parameters": parameters }],
            }))
        })
        .collect();
    json!({ "label": "Lueur", "actions": actions })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{cover, hub};
    use super::*;

    fn listed(class: &str, commands: &[&str], states: Value) -> Value {
        let commands: Vec<Value> = commands
            .iter()
            .map(|c| json!({ "commandName": c, "nparams": 0 }))
            .collect();
        json!({
            "deviceURL": "io://2001-1234-5678/12345",
            "label": " Volet salon ",
            "available": true,
            "enabled": true,
            "states": states,
            "definition": { "uiClass": class, "commands": commands },
        })
    }

    #[test]
    fn a_shutter_is_read_with_its_position_turned_over() {
        let h = hub(Family::Somfy, "somfy:2001-1234-5678", "192.168.1.2");
        let d = listed(
            "RollerShutter",
            &["open", "close", "stop", "setClosure"],
            json!([
                { "name": "core:ClosureState", "type": 1, "value": 30 },
                { "name": "core:MovingState", "type": 6, "value": true },
            ]),
        );
        let seen = device(&h, &d).unwrap();
        assert_eq!(seen.cover.id, "somfy:io://2001-1234-5678/12345");
        assert_eq!(seen.cover.name, "Volet salon");
        assert!(seen.cover.positionable);
        assert_eq!(
            seen.state,
            CoverState {
                position: Some(70),
                moving: true,
                preset: None,
            }
        );
    }

    #[test]
    fn a_one_way_motor_has_no_position() {
        let h = hub(Family::Somfy, "somfy:1", "192.168.1.2");
        let d = listed("RollerShutter", &["open", "close", "stop", "my"], json!([]));
        let seen = device(&h, &d).unwrap();
        assert!(!seen.cover.positionable);
        // It has a My all the same, though it never says where.
        assert_eq!(
            seen.state,
            CoverState {
                preset: Some(Preset::default()),
                ..CoverState::default()
            }
        );
    }

    #[test]
    fn my_is_read_and_set_as_the_favourite() {
        let h = hub(Family::Somfy, "somfy:1", "192.168.1.2");
        let my = |value: Value| {
            let d = listed(
                "RollerShutter",
                &["open", "close", "setClosure", "my", "setMemorized1Position"],
                json!([{ "name": "core:Memorized1PositionState", "type": 1, "value": value }]),
            );
            device(&h, &d).unwrap().state.preset.unwrap()
        };
        assert_eq!(
            my(json!(60)),
            Preset {
                position: Some(40),
                settable: true
            }
        );
        assert_eq!(my(json!(105)).position, None);
        let c = cover(
            CoverKind::Somfy {
                url: "io://1/2".into(),
            },
            true,
        );
        let sent = |m| scenario(&[(&c, m)])["actions"][0]["commands"][0].clone();
        assert_eq!(
            sent(CoverCommand::Favorite),
            json!({ "name": "my", "parameters": [] })
        );
        assert_eq!(
            sent(CoverCommand::KeepFavorite(40)),
            json!({ "name": "setMemorized1Position", "parameters": [60] })
        );
    }

    #[test]
    fn doors_gates_and_awnings_are_left_alone() {
        let h = hub(Family::Somfy, "somfy:1", "192.168.1.2");
        for class in ["GarageDoor", "Gate", "Awning", "Pergola", "Window", "Light"] {
            let d = listed(class, &["open", "close", "stop"], json!([]));
            assert!(device(&h, &d).is_none(), "{class}");
        }
    }

    #[test]
    fn everything_moves_in_one_scenario() {
        let c = cover(
            CoverKind::Somfy {
                url: "io://1/2".into(),
            },
            true,
        );
        let v = scenario(&[(&c, CoverCommand::Position(20)), (&c, CoverCommand::Open)]);
        assert_eq!(
            v,
            json!({ "label": "Lueur", "actions": [
                { "deviceURL": "io://1/2",
                  "commands": [{ "name": "setClosure", "parameters": [80] }] },
                { "deviceURL": "io://1/2", "commands": [{ "name": "open", "parameters": [] }] },
            ]})
        );
    }

    #[test]
    fn the_token_must_be_for_this_box() {
        let list = json!([{ "gatewayId": "2001-1234-5678" }]);
        assert!(names_gateway(&list, "somfy:2001-1234-5678"));
        assert!(!names_gateway(&list, "somfy:2001-0000-0000"));
        assert!(!names_gateway(&json!({}), "somfy:2001-1234-5678"));
        assert!(valid_pin("2001-1234-5678"));
        assert!(!valid_pin("2001/../5678"));
    }
}
