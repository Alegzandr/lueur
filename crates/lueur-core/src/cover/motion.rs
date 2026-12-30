//! Motion Blinds bridges and Wi-Fi motors, sold under many names: Brel
//! Home, Coulisse, Dooya, Bloc Blinds, Gaviota, 3 Day Blinds and others.
//!
//! They speak JSON over UDP. Reading is open to anyone; a command carries a
//! proof of the key the maker's app shows: the token the bridge last gave
//! out, encrypted with it. The key itself never leaves this computer.

use super::{
    Cover, CoverCommand, CoverHub, CoverKind, CoverState, Family, Preset, Seen, flip, invalid,
    percent, text,
};
use crate::device::common;
use aes::cipher::{BlockCipherEncrypt, KeyInit};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const GROUP: Ipv4Addr = Ipv4Addr::new(238, 0, 0, 18);
const PORT: u16 = 32100;
pub const ID_PREFIX: &str = "motion:";

/// How long one datagram may take to be answered before it goes out again.
const WAIT: Duration = Duration::from_millis(1200);
const TRIES: usize = 3;
/// An answer near this long is one part of a list that goes on in the next
/// datagram.
const PART: usize = 900;

/// The bridges.
const BRIDGES: [&str; 2] = ["02000001", "02000002"];
/// The motors with one rail, behind a bridge or on Wi-Fi themselves. Gates
/// and the blinds with two rails are other types.
const MOTORS: [&str; 4] = ["10000000", "10000011", "22000000", "22000002"];
/// What a motor may still turn out to be once read, that Lueur leaves alone:
/// a gate, an awning, a radio receiver, a switch, or a blind with two rails.
const LEFT_OUT: [u64; 8] = [7, 8, 9, 17, 24, 27, 43, 44];

/// A key as the app shows it: 16 characters, dashes included.
pub fn valid_key(key: &str) -> bool {
    key.len() == 16 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A message number, as the protocol wants it: the time, down to the
/// millisecond, written as one long number.
fn message_id() -> String {
    stamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

/// `YYYYMMDDHHMMSSmmm`, in UTC.
fn stamp(since_epoch: Duration) -> String {
    let secs = since_epoch.as_secs();
    // Days to a date, by Howard Hinnant's `civil_from_days`.
    let z = secs / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    let (h, m, s) = (secs / 3600 % 24, secs / 60 % 60, secs % 60);
    let ms = since_epoch.subsec_millis();
    format!("{year:04}{month:02}{day:02}{h:02}{m:02}{s:02}{ms:03}")
}

fn socket() -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    socket.set_write_timeout(Some(Duration::from_millis(500)))?;
    Ok(socket)
}

fn quiet(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

pub(super) fn browse(timeout: Duration) -> io::Result<Vec<CoverHub>> {
    let socket = socket()?;
    let ask = json!({ "msgType": "GetDeviceList", "msgID": message_id() }).to_string();
    let interfaces = common::lan_interfaces();
    let shout = || {
        for iface in &interfaces {
            if socket2::SockRef::from(&socket)
                .set_multicast_if_v4(iface)
                .is_ok()
            {
                let _ = socket.send_to(ask.as_bytes(), SocketAddrV4::new(GROUP, PORT));
            }
        }
    };
    shout();
    let mut found: HashMap<String, CoverHub> = HashMap::new();
    let deadline = Instant::now() + timeout;
    let mut again = Instant::now() + Duration::from_secs(1);
    let mut buf = [0u8; 8192];
    while Instant::now() < deadline {
        if Instant::now() >= again {
            again += Duration::from_secs(1);
            shout();
        }
        match socket.recv_from(&mut buf) {
            Ok((n, from)) => {
                if let Some(hub) = serde_json::from_slice(&buf[..n])
                    .ok()
                    .and_then(|v| heard(&v, &from.ip().to_string()))
                    && found.len() < common::MAX_FOUND
                {
                    found.insert(hub.ip.clone(), hub);
                }
            }
            Err(e) if quiet(&e) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(found.into_values().collect())
}

fn heard(v: &Value, ip: &str) -> Option<CoverHub> {
    if text(v, "msgType") != "GetDeviceListAck" {
        return None;
    }
    let kind = text(v, "deviceType");
    if !BRIDGES.contains(&kind.as_str()) && !MOTORS.contains(&kind.as_str()) {
        return None;
    }
    let mac = mac(v)?;
    Some(CoverHub::heard(
        Family::Motion,
        format!("{ID_PREFIX}{mac}"),
        "Motion Blinds".into(),
        ip.into(),
        PORT,
    ))
}

/// A device's address on its bridge, as the messages name it.
fn mac(v: &Value) -> Option<String> {
    let mac = text(v, "mac");
    let ok = (8..=20).contains(&mac.len()) && mac.bytes().all(|b| b.is_ascii_hexdigit());
    ok.then_some(mac)
}

/// Send `message` to `hub` until it answers with `ack`. A long answer comes
/// in several datagrams, which `more` waits for.
fn ask(hub: &CoverHub, message: &Value, ack: &str, more: bool) -> io::Result<Vec<Value>> {
    let socket = common::udp_to(&hub.ip, hub.port)?;
    let raw = message.to_string();
    let mut buf = [0u8; 8192];
    for _ in 0..TRIES {
        socket.send(raw.as_bytes())?;
        let mut answers: Vec<Value> = Vec::new();
        let mut deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            socket.set_read_timeout(Some(left))?;
            let n = match socket.recv(&mut buf) {
                Ok(n) => n,
                Err(e) if quiet(&e) => continue,
                // Nothing listens on that port.
                Err(e) => return Err(e),
            };
            let Ok(v) = serde_json::from_slice::<Value>(&buf[..n]) else {
                continue;
            };
            if text(&v, "msgType") != ack {
                continue;
            }
            answers.push(v);
            if !more || n < PART {
                return Ok(answers);
            }
            deadline = Instant::now() + Duration::from_millis(400);
        }
        if !answers.is_empty() {
            return Ok(answers);
        }
    }
    Err(io::Error::from(io::ErrorKind::TimedOut))
}

/// The motors a bridge lists, as address and type, and the token to prove
/// the key with.
struct Listing {
    token: String,
    motors: Vec<(String, String)>,
}

fn list(hub: &CoverHub) -> io::Result<Listing> {
    let message = json!({ "msgType": "GetDeviceList", "msgID": message_id() });
    listing(&ask(hub, &message, "GetDeviceListAck", true)?)
        .ok_or_else(|| invalid("the bridge listed nothing"))
}

fn listing(answers: &[Value]) -> Option<Listing> {
    let token = answers.iter().find_map(|v| {
        let token = text(v, "token");
        (!token.is_empty()).then_some(token)
    })?;
    let mut motors: Vec<(String, String)> = Vec::new();
    for v in answers {
        // A Wi-Fi motor may only name itself.
        let listed = v.get("data").and_then(Value::as_array);
        for d in listed.into_iter().flatten().chain([v]) {
            let kind = text(d, "deviceType");
            if let Some(mac) = mac(d)
                && MOTORS.contains(&kind.as_str())
                && !motors.iter().any(|(m, _)| *m == mac)
            {
                motors.push((mac, kind));
            }
        }
    }
    Some(Listing { token, motors })
}

/// The proof of `key` a command carries: `token` encrypted with it.
fn proof(key: &str, token: &str) -> io::Result<String> {
    let bad = || io::Error::new(io::ErrorKind::PermissionDenied, "not a Motion Blinds key");
    if !valid_key(key) {
        return Err(bad());
    }
    let cipher = aes::Aes128::new_from_slice(key.as_bytes()).map_err(|_| bad())?;
    let mut block = aes::Block::try_from(token.as_bytes())
        .map_err(|_| invalid("the bridge gave an odd token"))?;
    cipher.encrypt_block(&mut block);
    Ok(block.iter().map(|b| format!("{b:02X}")).collect())
}

/// Pair with the bridge `found`, with the key the user copied from the app.
/// It is checked by asking a motor how it is, which moves nothing.
pub fn pair(found: &CoverHub, key: &str) -> io::Result<CoverHub> {
    common::ipv4(&found.ip)?;
    let hub = CoverHub {
        credential: key.trim().to_string(),
        ..found.clone()
    };
    let listing = list(&hub)?;
    let proof = proof(&hub.credential, &listing.token)?;
    if let Some((mac, kind)) = listing.motors.first() {
        write(&hub, (mac, kind), &proof, json!({ "operation": 5 }))?;
    }
    Ok(hub)
}

fn write(hub: &CoverHub, (mac, kind): (&str, &str), proof: &str, data: Value) -> io::Result<()> {
    let message = json!({
        "msgType": "WriteDevice",
        "mac": mac,
        "deviceType": kind,
        "AccessToken": proof,
        "msgID": message_id(),
        "data": data,
    });
    let answers = ask(hub, &message, "WriteDeviceAck", false)?;
    match answers.iter().find_map(refusal) {
        Some(why) => Err(io::Error::new(io::ErrorKind::PermissionDenied, why)),
        None => Ok(()),
    }
}

/// Why the bridge would not do it, if it says so.
fn refusal(v: &Value) -> Option<String> {
    let why = text(v, "actionResult");
    (!why.is_empty()).then_some(why)
}

pub(super) fn read(hub: &CoverHub) -> io::Result<Vec<Seen>> {
    let listing = list(hub)?;
    let mut out = Vec::new();
    for (mac, kind) in listing.motors.iter().take(super::MAX_PER_HUB) {
        let message = json!({
            "msgType": "ReadDevice",
            "mac": mac,
            "deviceType": kind,
            "msgID": message_id(),
        });
        // One motor the bridge has lost does not hide the others.
        let Ok(answers) = ask(hub, &message, "ReadDeviceAck", false) else {
            continue;
        };
        out.extend(answers.iter().find_map(|v| motor(hub, mac, kind, v)));
    }
    Ok(out)
}

fn motor(hub: &CoverHub, mac: &str, kind: &str, v: &Value) -> Option<Seen> {
    let data = v.get("data")?;
    let number = |key: &str| data.get(key).and_then(Value::as_u64);
    if number("type").is_some_and(|t| LEFT_OUT.contains(&t)) {
        return None;
    }
    // A one-way motor never says where it is, nor goes to a position.
    let position = data
        .get("currentPosition")
        .filter(|_| number("wirelessMode") != Some(0))
        .and_then(percent)
        .map(flip);
    Some(Seen {
        cover: Cover {
            id: format!("{ID_PREFIX}{mac}"),
            hub: hub.id.clone(),
            // The bridge has no name to give.
            name: String::new(),
            model: String::new(),
            ip: hub.ip.clone(),
            port: hub.port,
            kind: CoverKind::Motion {
                mac: mac.into(),
                device_type: kind.into(),
            },
            positionable: position.is_some(),
            favorite: None,
        },
        state: CoverState {
            position,
            moving: position.is_some() && matches!(number("operation"), Some(0 | 1)),
            // The motor has a third limit between the two ends: its
            // favourite, recorded with its remote.
            preset: (number("currentState") == Some(4)).then(Preset::default),
        },
    })
}

pub(super) fn send(hub: &CoverHub, cover: &Cover, command: CoverCommand) -> io::Result<()> {
    let CoverKind::Motion { mac, device_type } = &cover.kind else {
        return Err(invalid("not a Motion Blinds motor"));
    };
    // The token changes when the bridge restarts, so it is asked for anew.
    let proof = proof(&hub.credential, &list(hub)?.token)?;
    write(hub, (mac, device_type), &proof, operation(command)?)
}

fn operation(command: CoverCommand) -> io::Result<Value> {
    Ok(match command {
        CoverCommand::Close => json!({ "operation": 0 }),
        CoverCommand::Open => json!({ "operation": 1 }),
        CoverCommand::Stop => json!({ "operation": 2 }),
        CoverCommand::Position(p) => json!({ "targetPosition": flip(p) }),
        CoverCommand::Favorite => json!({ "operation": 12 }),
        CoverCommand::KeepFavorite(_) => return Err(super::no_preset()),
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::hub;
    use super::*;

    #[test]
    fn the_key_is_proved_without_being_sent() {
        // The expected block was worked out with OpenSSL.
        let proved = proof("abcd1234-56ef-78", "0123456789ABCDEF").unwrap();
        assert_eq!(proved.len(), 32);
        assert!(proved.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(proved, "8BE57C4DF9CFDE45AC3A99242AC4E5BE");
        assert!(proof("short", "0123456789ABCDEF").is_err());
        assert!(proof("abcd1234-56ef-78", "short").is_err());
    }

    #[test]
    fn a_bridge_lists_its_motors_over_several_datagrams() {
        let part = |macs: &[(&str, &str)]| {
            json!({
                "msgType": "GetDeviceListAck", "mac": "f008d1c80000",
                "deviceType": "02000001", "token": "0123456789ABCDEF",
                "data": macs.iter().map(|(m, t)| json!({ "mac": m, "deviceType": t }))
                    .collect::<Vec<_>>(),
            })
        };
        let all = listing(&[
            part(&[
                ("f008d1c80000", "02000001"),
                ("f008d1c800000001", "10000000"),
            ]),
            part(&[
                ("f008d1c800000002", "10000000"),
                ("f008d1c800000003", "22000005"),
            ]),
        ])
        .unwrap();
        assert_eq!(all.token, "0123456789ABCDEF");
        // The bridge itself and the gate are not motors to move.
        assert_eq!(all.motors.len(), 2);
        let hub = heard(&part(&[]), "192.168.1.8").unwrap();
        assert_eq!(hub.id, "motion:f008d1c80000");
        let gate = json!({ "msgType": "GetDeviceListAck", "mac": "f008d1c80000",
            "deviceType": "22000005", "token": "0123456789ABCDEF" });
        assert!(heard(&gate, "192.168.1.8").is_none());
    }

    #[test]
    fn messages_are_numbered_by_the_time() {
        let at = |s: u64, ms: u32| stamp(Duration::new(s, ms * 1_000_000));
        assert_eq!(at(0, 0), "19700101000000000");
        assert_eq!(at(951_827_696, 7), "20000229123456007");
        assert_eq!(at(1_798_761_599, 999), "20261231235959999");
    }

    #[test]
    fn a_wifi_motor_is_its_own_bridge() {
        let v = json!({ "msgType": "GetDeviceListAck", "mac": "f008d1c80009",
            "deviceType": "22000002", "token": "0123456789ABCDEF" });
        assert_eq!(listing(&[v]).unwrap().motors.len(), 1);
    }

    #[test]
    fn motors_are_read_with_their_position_turned_over() {
        let h = hub(Family::Motion, "motion:f008d1c80000", "192.168.1.8");
        let mut v = json!({ "data": { "type": 1, "operation": 1, "currentPosition": 20,
            "wirelessMode": 1 } });
        let seen = motor(&h, "f008d1c800000001", "10000000", &v).unwrap();
        assert_eq!(
            seen.state,
            CoverState {
                position: Some(80),
                moving: true,
                preset: None,
            }
        );
        v["data"]["currentState"] = json!(4);
        let seen = motor(&h, "f008d1c800000001", "10000000", &v).unwrap();
        assert_eq!(seen.state.preset, Some(Preset::default()));
        v["data"]["currentState"] = json!(3);
        v["data"]["wirelessMode"] = json!(0);
        let one_way = motor(&h, "f008d1c800000001", "10000000", &v).unwrap();
        assert!(!one_way.cover.positionable);
        assert_eq!(one_way.state, CoverState::default());
        v["data"]["type"] = json!(8);
        assert!(motor(&h, "f008d1c800000001", "10000000", &v).is_none());
    }

    #[test]
    fn commands_read_as_the_bridge_expects() {
        assert_eq!(
            operation(CoverCommand::Open).unwrap(),
            json!({ "operation": 1 })
        );
        assert_eq!(
            operation(CoverCommand::Position(100)).unwrap(),
            json!({ "targetPosition": 0 })
        );
        assert_eq!(
            refusal(&json!({ "actionResult": "AccessToken error" })).as_deref(),
            Some("AccessToken error")
        );
        assert_eq!(refusal(&json!({ "data": {} })), None);
    }
}
