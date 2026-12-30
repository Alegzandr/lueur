//! Hunter Douglas and Luxaflex PowerView shades, through their hub: the
//! first two generations' `/api`, and the third's `/home`.
//!
//! The hub takes commands from anyone on the network, so there is nothing to
//! pair.

use super::{
    Cover, CoverCommand, CoverHub, CoverKind, CoverState, Family, Seen, from_base64, invalid, json,
};
use crate::device::mdns;
use serde_json::{Value, json};
use std::io;
use std::time::Duration;

pub const ID_PREFIX: &str = "powerview:";
const PORT: u16 = 80;
/// A fully open shade, in the units of the first two generations.
const MAX: f64 = 65535.0;

/// What a shade does with its positions, as the hub's capability codes say:
/// one rail, or two, or slats alone.
mod shape {
    /// One rail coming up from the bottom, or drawn aside.
    pub const PLAIN: u32 = 0;
    pub const TILT_ONLY: u32 = 5;
    /// The rail comes down from the top, so its position runs the other way.
    pub const TOP_DOWN: u32 = 6;
    /// Two rails with the fabric in between.
    pub const TOP_DOWN_BOTTOM_UP: u32 = 7;
    /// A sheer shade in front of a blackout one.
    pub const DUAL: u32 = 8;
}

pub(super) fn browse(timeout: Duration) -> io::Result<Vec<CoverHub>> {
    let (old, new) = std::thread::scope(|scope| {
        let old = scope.spawn(|| mdns::browse("_powerview._tcp.local", timeout));
        let new = mdns::browse("_powerview-g3._tcp.local", timeout);
        (old.join().unwrap_or_else(|_| Ok(Vec::new())), new)
    });
    let mut heard = new?;
    heard.extend(old?);
    Ok(heard
        .into_iter()
        .map(|i| {
            CoverHub::heard(
                Family::PowerView,
                format!("{ID_PREFIX}{}", i.name),
                "PowerView".into(),
                i.ip,
                PORT,
            )
        })
        .collect())
}

pub(super) fn read(hub: &CoverHub) -> io::Result<Vec<Seen>> {
    // Only the third generation has a gateway page; the others answer 404.
    let gateway = super::checked(
        crate::device::http::request("GET", &hub.ip, hub.port, "/gateway", None, super::TIMEOUT)?,
        &[400, 404, 405, 500],
    )?;
    if gateway.ok()
        && let Ok(info) = json(&gateway)
        && let Some(serial) = info.pointer("/config/serialNumber").and_then(Value::as_str)
    {
        let shades = json(&hub.clear("GET", "/home/shades", None)?)?;
        return Ok(shades_in(hub, serial, 3, shades.as_array()));
    }
    let user = json(&hub.clear("GET", "/api/userdata", None)?)?;
    let serial = user
        .pointer("/userData/serialNumber")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("the hub has no serial number"))?;
    let shades = json(&hub.clear("GET", "/api/shades", None)?)?;
    let list = shades.get("shadeData").and_then(Value::as_array);
    Ok(shades_in(hub, serial, 2, list))
}

fn shades_in(
    hub: &CoverHub,
    serial: &str,
    generation: u8,
    shades: Option<&Vec<Value>>,
) -> Vec<Seen> {
    shades
        .into_iter()
        .flatten()
        .filter_map(|s| shade(hub, serial, generation, s))
        .collect()
}

/// The shape of a shade: from its type where that is known, since some hubs
/// leave the capability code out, else from the code.
fn shape_of(kind: u64, code: Option<u64>) -> u32 {
    match kind {
        40 | 66 => shape::TILT_ONLY,
        7 => shape::TOP_DOWN,
        8 | 9 | 33 | 47 => shape::TOP_DOWN_BOTTOM_UP,
        38 | 65 | 79 | 81 | 95 => shape::DUAL,
        _ => match code {
            Some(5) => shape::TILT_ONLY,
            Some(6) => shape::TOP_DOWN,
            Some(7) => shape::TOP_DOWN_BOTTOM_UP,
            Some(8..=11) => shape::DUAL,
            _ => shape::PLAIN,
        },
    }
}

fn shade(hub: &CoverHub, serial: &str, generation: u8, s: &Value) -> Option<Seen> {
    let id = u32::try_from(s.get("id").and_then(Value::as_u64)?).ok()?;
    let shape = shape_of(
        s.get("type").and_then(Value::as_u64).unwrap_or(0),
        s.get("capabilities").and_then(Value::as_u64),
    );
    // Slats that only turn open and close nothing.
    if shape == shape::TILT_ONLY {
        return None;
    }
    let name = s
        .get("ptName")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            let raw = s.get("name").and_then(Value::as_str)?;
            Some(match from_base64(raw).map(String::from_utf8) {
                Some(Ok(name)) => name,
                _ => raw.to_string(),
            })
        })
        .unwrap_or_default();
    let serial = serial.to_ascii_lowercase();
    Some(Seen {
        cover: Cover {
            id: format!("{ID_PREFIX}{serial}:{id}"),
            hub: format!("{ID_PREFIX}{serial}"),
            name: super::text(&json!({ "n": name }), "n"),
            model: "PowerView".into(),
            ip: hub.ip.clone(),
            port: hub.port,
            kind: CoverKind::PowerView {
                shade: id,
                shape,
                generation,
            },
            positionable: true,
            favorite: None,
        },
        state: CoverState {
            position: s
                .get("positions")
                .and_then(|p| opening(p, generation))
                .map(|p| if shape == shape::TOP_DOWN { 100 - p } else { p }),
            // The hub says where a shade was sent, not that it is on its
            // way.
            moving: false,
            preset: None,
        },
    })
}

/// How far the main rail is open, whatever the generation's units.
fn opening(positions: &Value, generation: u8) -> Option<u8> {
    let share = if generation >= 3 {
        positions.get("primary").and_then(Value::as_f64)?
    } else {
        // Two slots, each naming what it is about: 1 is the main rail.
        let slot = |n: u8| {
            (positions.get(format!("posKind{n}")).and_then(Value::as_u64) == Some(1))
                .then(|| {
                    positions
                        .get(format!("position{n}"))
                        .and_then(Value::as_f64)
                })
                .flatten()
        };
        // Without a main rail the front shade is down and only the one
        // behind it, or its slats, has a position.
        slot(1).or_else(|| slot(2)).unwrap_or(0.0) / MAX
    };
    super::percent(&json!((share * 100.0).round()))
}

pub(super) fn send(hub: &CoverHub, cover: &Cover, command: CoverCommand) -> io::Result<()> {
    let (path, body) = request(cover, command)?;
    hub.clear("PUT", &path, body.as_ref()).map(drop)
}

fn request(cover: &Cover, command: CoverCommand) -> io::Result<(String, Option<Value>)> {
    let CoverKind::PowerView {
        shade,
        shape,
        generation,
    } = cover.kind
    else {
        return Err(invalid("not a PowerView shade"));
    };
    let new = generation >= 3;
    // The main rail, and the second one where it has to be told as well.
    let (primary, secondary) = match command {
        CoverCommand::Stop if new => {
            return Ok((format!("/home/shades/stop?ids={shade}"), None));
        }
        CoverCommand::Stop => {
            return Ok((
                format!("/api/shades/{shade}"),
                Some(json!({ "shade": { "motion": "stop" } })),
            ));
        }
        CoverCommand::Open => (Some(100), None),
        CoverCommand::Close | CoverCommand::Position(0) => match shape {
            // Closing the blackout shade behind brings the sheer one down
            // with it.
            shape::DUAL => (None, Some(0)),
            _ => (Some(0), None),
        },
        CoverCommand::Position(p) => (Some(p), None),
        CoverCommand::Favorite | CoverCommand::KeepFavorite(_) => return Err(super::no_preset()),
    };
    let primary = primary.map(|p| if shape == shape::TOP_DOWN { 100 - p } else { p });
    // The top rail stays up, so the fabric covers what the bottom one sets.
    let secondary = if shape == shape::TOP_DOWN_BOTTOM_UP {
        Some(0)
    } else {
        secondary
    };
    if new {
        let mut positions = serde_json::Map::new();
        for (rail, at) in [("primary", primary), ("secondary", secondary)] {
            if let Some(at) = at {
                positions.insert(rail.into(), json!(f64::from(at) / 100.0));
            }
        }
        return Ok((
            format!("/home/shades/positions?ids={shade}"),
            Some(json!({ "positions": positions })),
        ));
    }
    let mut positions = serde_json::Map::new();
    let mut slot = 1;
    for (rail, at) in [(1, primary), (2, secondary)] {
        if let Some(at) = at {
            let raw = (f64::from(at) / 100.0 * MAX).round() as u32;
            positions.insert(format!("posKind{slot}"), json!(rail));
            positions.insert(format!("position{slot}"), json!(raw));
            slot += 1;
        }
    }
    Ok((
        format!("/api/shades/{shade}"),
        Some(json!({ "shade": { "id": shade, "positions": positions } })),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{cover, hub};
    use super::*;

    fn on(shape: u32, generation: u8) -> Cover {
        cover(
            CoverKind::PowerView {
                shade: 7,
                shape,
                generation,
            },
            true,
        )
    }

    #[test]
    fn shades_of_both_generations_are_read() {
        let h = hub(Family::PowerView, "powerview:x", "192.168.1.5");
        let old = json!({ "id": 45123, "type": 6, "name": "U2Fsb24=",
            "positions": { "posKind1": 1, "position1": 32768 } });
        let seen = shade(&h, "ABC1", 2, &old).unwrap();
        assert_eq!(seen.cover.id, "powerview:abc1:45123");
        assert_eq!(seen.cover.name, "Salon");
        assert_eq!(seen.state.position, Some(50));
        let new = json!({ "id": 7, "type": 7, "ptName": "Bureau", "capabilities": 6,
            "positions": { "primary": 0.25, "secondary": 0.0 } });
        let seen = shade(&h, "ABC1", 3, &new).unwrap();
        assert_eq!(seen.cover.name, "Bureau");
        // A top down shade counts the other way round.
        assert_eq!(seen.state.position, Some(75));
        let slats = json!({ "id": 8, "type": 66, "positions": { "tilt": 0.5 } });
        assert!(shade(&h, "ABC1", 3, &slats).is_none());
    }

    #[test]
    fn a_plain_shade_takes_one_position() {
        assert_eq!(
            request(&on(shape::PLAIN, 2), CoverCommand::Position(50)).unwrap(),
            (
                "/api/shades/7".into(),
                Some(json!({ "shade": { "id": 7,
                    "positions": { "posKind1": 1, "position1": 32768 } } }))
            )
        );
        assert_eq!(
            request(&on(shape::PLAIN, 3), CoverCommand::Open).unwrap(),
            (
                "/home/shades/positions?ids=7".into(),
                Some(json!({ "positions": { "primary": 1.0 } }))
            )
        );
        assert_eq!(
            request(&on(shape::PLAIN, 3), CoverCommand::Stop).unwrap(),
            ("/home/shades/stop?ids=7".into(), None)
        );
    }

    #[test]
    fn the_second_rail_follows_where_there_is_one() {
        let body = |shape, command| request(&on(shape, 3), command).unwrap().1.unwrap();
        assert_eq!(
            body(shape::TOP_DOWN_BOTTOM_UP, CoverCommand::Open),
            json!({ "positions": { "primary": 1.0, "secondary": 0.0 } })
        );
        assert_eq!(
            body(shape::DUAL, CoverCommand::Close),
            json!({ "positions": { "secondary": 0.0 } })
        );
        assert_eq!(
            body(shape::TOP_DOWN, CoverCommand::Open),
            json!({ "positions": { "primary": 0.0 } })
        );
        assert_eq!(
            request(&on(shape::DUAL, 2), CoverCommand::Close).unwrap().1,
            Some(json!({ "shade": { "id": 7,
                "positions": { "posKind1": 2, "position1": 0 } } }))
        );
    }
}
