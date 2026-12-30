//! What accepting an offer of bulbs does to the room.
//!
//! A bulb this computer already drives keeps its light where it stands on the
//! plan: only its name and what it is reached by are brought up to date, and
//! the keys this computer holds for it stay: those that came with the offer
//! are the shell's, which gives them to the bulbs that lack one. A bulb it does not have yet gets a new light, where new lights go.
//! Kept apart from the page so it can be tested without a window.

use crate::views::devices::actions::{MAX_LIGHT_NAME, fresh_positions, new_light};
use lueur_core::config::{AppConfig, DeviceBinding};
use lueur_core::cover::Cover;
use lueur_core::device::DeviceKind;
use lueur_shell::share::SharedBulb;

/// What an accepted offer changed.
#[derive(Debug, Default, PartialEq)]
pub struct Merged {
    /// The lights made for bulbs this computer did not have, in the offer's
    /// order, to place on the plan.
    pub added: Vec<String>,
    /// How many lights already had their bulb and were brought up to date.
    pub updated: usize,
    /// How many curtains the room did not have, and how many of those it had
    /// took another name.
    pub covers_added: usize,
    pub covers_updated: usize,
}

/// Take the offered `bulbs` into `config`. `blank_name` names a new light
/// whose bulb came without a name, as "Light 3".
pub fn merge(
    config: &mut AppConfig,
    bulbs: &[SharedBulb],
    blank_name: impl Fn(&AppConfig) -> String,
) -> Merged {
    let mut merged = Merged::default();
    let mut fresh: Vec<&SharedBulb> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for bulb in bulbs {
        // A bulb is known by its device id: without one it cannot be told
        // from another, and twice in one offer it is taken once.
        if bulb.device_id.is_empty() || seen.contains(&bulb.device_id.as_str()) {
            continue;
        }
        seen.push(&bulb.device_id);
        let name = clean(&bulb.name);
        let lights = &mut config.room.lights;
        let known = config
            .bindings
            .iter_mut()
            .find(|b| b.device_id == bulb.device_id && lights.iter().any(|l| l.id == b.light_id));
        match known {
            Some(binding) => {
                if let Some(name) = &name {
                    if let Some(light) = lights.iter_mut().find(|l| l.id == binding.light_id) {
                        light.name = name.clone();
                    }
                    binding.name = name.clone();
                }
                binding.ip = bulb.ip.clone();
                binding.port = bulb.port;
                binding.model = bulb.model.clone();
                update_kind(&mut binding.kind, &bulb.kind);
                merged.updated += 1;
            }
            None => {
                // A binding left over from a light gone from the room would
                // otherwise hold the bulb twice.
                config.bindings.retain(|b| b.device_id != bulb.device_id);
                fresh.push(bulb);
            }
        }
    }
    let spots = fresh_positions(config, fresh.len());
    for (bulb, pos) in fresh.into_iter().zip(spots) {
        let name = clean(&bulb.name).unwrap_or_else(|| blank_name(config));
        let light = new_light(name.clone(), pos);
        config.bindings.push(DeviceBinding {
            light_id: light.id.clone(),
            device_id: bulb.device_id.clone(),
            ip: bulb.ip.clone(),
            port: bulb.port,
            model: bulb.model.clone(),
            name,
            kind: bulb.kind.clone(),
        });
        merged.added.push(light.id.clone());
        config.room.lights.push(light);
    }
    merged
}

/// Give the curtains the room already has the names offered. Nothing else is
/// taken: where one is and what it is reached by, a search here knows better
/// than another computer. Returns how many changed.
pub fn rename_known(config: &mut AppConfig, offered: &[Cover]) -> usize {
    let mut renamed = 0;
    for cover in &mut config.covers {
        let name = offered
            .iter()
            .find(|o| o.id == cover.id)
            .and_then(|o| clean(&o.name));
        if let Some(name) = name
            && name != cover.name
        {
            cover.name = name;
            renamed += 1;
        }
    }
    renamed
}

/// A name as a light may have it, or none when there is nothing to it.
fn clean(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(MAX_LIGHT_NAME).collect();
    (!name.is_empty()).then_some(name)
}

/// Bring a bulb's kind up to date from the one offered. Within the same
/// family only what says where the bulb is and how it speaks is taken: the
/// keys this computer holds stay, as the offer has none, and a detail the
/// sender did not know yet (empty) does not wipe the one known here. A bulb
/// that turns out to be of another family is taken as offered.
fn update_kind(local: &mut DeviceKind, offered: &DeviceKind) {
    let take = |mine: &mut String, theirs: &String| {
        if !theirs.is_empty() {
            mine.clone_from(theirs);
        }
    };
    match (local, offered) {
        (DeviceKind::Hue { light, .. }, DeviceKind::Hue { light: theirs, .. }) => {
            take(light, theirs);
        }
        (DeviceKind::Lifx { target }, DeviceKind::Lifx { target: theirs }) => take(target, theirs),
        (
            DeviceKind::Tuya { version, dps, .. },
            DeviceKind::Tuya {
                version: their_version,
                dps: their_dps,
                ..
            },
        ) => {
            take(version, their_version);
            *dps = *their_dps;
        }
        (local, offered) if local.family() == offered.family() => {}
        (local, offered) => *local = offered.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lueur_core::geometry::Vec2;

    fn bulb(id: &str, name: &str, kind: DeviceKind) -> SharedBulb {
        SharedBulb {
            device_id: id.into(),
            ip: "10.255.255.9".into(),
            port: 4000,
            model: "new".into(),
            name: name.into(),
            kind,
        }
    }

    /// A room with one light, "Desk" at (100, 200), bound to device `id`.
    fn room_with(id: &str, kind: DeviceKind) -> AppConfig {
        let mut c = AppConfig::default();
        c.room.lights.clear();
        c.bindings.clear();
        let light = new_light("Desk".into(), Vec2::new(100.0, 200.0));
        c.bindings.push(DeviceBinding {
            light_id: light.id.clone(),
            device_id: id.into(),
            ip: "10.255.255.1".into(),
            port: 55443,
            model: "old".into(),
            name: "Desk".into(),
            kind,
        });
        c.room.lights.push(light);
        c
    }

    fn unnamed(_: &AppConfig) -> String {
        "Light 9".into()
    }

    #[test]
    fn a_known_bulb_stays_in_place_and_takes_the_new_details() {
        let mut c = room_with("y1", DeviceKind::Yeelight);
        let m = merge(&mut c, &[bulb("y1", "Lamp", DeviceKind::Yeelight)], unnamed);
        assert_eq!(
            m,
            Merged {
                updated: 1,
                ..Merged::default()
            }
        );
        assert_eq!(c.room.lights.len(), 1);
        let light = &c.room.lights[0];
        assert_eq!((light.pos.x, light.pos.y), (100.0, 200.0));
        assert_eq!(light.name, "Lamp");
        let b = &c.bindings[0];
        assert_eq!(b.light_id, light.id);
        assert_eq!((b.ip.as_str(), b.port), ("10.255.255.9", 4000));
        assert_eq!((b.model.as_str(), b.name.as_str()), ("new", "Lamp"));
    }

    #[test]
    fn a_known_bulb_keeps_the_keys_held_here() {
        let mut c = room_with(
            "hue-1",
            DeviceKind::Hue {
                username: "user".into(),
                light: "1".into(),
                cert: "cert".into(),
                clientkey: "ck".into(),
            },
        );
        let offered = DeviceKind::Hue {
            username: String::new(),
            light: "7".into(),
            cert: String::new(),
            clientkey: String::new(),
        };
        merge(&mut c, &[bulb("hue-1", "Lamp", offered)], unnamed);
        assert_eq!(
            c.bindings[0].kind,
            DeviceKind::Hue {
                username: "user".into(),
                light: "7".into(),
                cert: "cert".into(),
                clientkey: "ck".into(),
            }
        );

        let mut c = room_with(
            "np",
            DeviceKind::Nanoleaf {
                token: "tok".into(),
            },
        );
        merge(
            &mut c,
            &[bulb(
                "np",
                "",
                DeviceKind::Nanoleaf {
                    token: String::new(),
                },
            )],
            unnamed,
        );
        assert_eq!(
            c.bindings[0].kind,
            DeviceKind::Nanoleaf {
                token: "tok".into()
            }
        );
        // Offered without a name, the light keeps its own.
        assert_eq!(c.room.lights[0].name, "Desk");
    }

    #[test]
    fn a_tuya_bulb_keeps_its_key_and_a_version_known_here() {
        let mut c = room_with(
            "tuya-1",
            DeviceKind::Tuya {
                key: "secret".into(),
                version: "3.3".into(),
                dps: Default::default(),
            },
        );
        let mut dps = lueur_core::device::tuya::TuyaDps::default();
        dps.legacy = !dps.legacy;
        let offered = DeviceKind::Tuya {
            key: String::new(),
            version: String::new(),
            dps,
        };
        merge(&mut c, &[bulb("tuya-1", "Lamp", offered)], unnamed);
        assert_eq!(
            c.bindings[0].kind,
            DeviceKind::Tuya {
                key: "secret".into(),
                version: "3.3".into(),
                dps,
            }
        );
    }

    #[test]
    fn a_bulb_of_another_family_is_taken_as_offered() {
        let mut c = room_with(
            "x",
            DeviceKind::Nanoleaf {
                token: "tok".into(),
            },
        );
        merge(&mut c, &[bulb("x", "Lamp", DeviceKind::Wiz)], unnamed);
        assert_eq!(c.bindings[0].kind, DeviceKind::Wiz);
    }

    #[test]
    fn a_new_bulb_gets_a_light_of_its_own() {
        let mut c = room_with("y1", DeviceKind::Yeelight);
        let m = merge(
            &mut c,
            &[
                bulb("w1", "Shelf", DeviceKind::Wiz),
                bulb("w2", "  ", DeviceKind::Wiz),
                bulb("w1", "Twice", DeviceKind::Wiz),
                bulb("", "No id", DeviceKind::Wiz),
            ],
            unnamed,
        );
        assert_eq!(m.updated, 0);
        assert_eq!(m.added.len(), 2);
        assert_eq!(c.room.lights.len(), 3);
        let names: Vec<_> = c.room.lights.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Desk", "Shelf", "Light 9"]);
        for id in &m.added {
            let b = c.binding_for(id).expect("a new light has its bulb");
            assert!(b.device_id.starts_with('w'));
        }
        // New lights never land on the one already there.
        for light in &c.room.lights[1..] {
            assert!((light.pos.x - 100.0).hypot(light.pos.y - 200.0) > 1.0);
        }
    }

    #[test]
    fn a_curtain_known_here_only_takes_its_new_name() {
        use lueur_core::cover::CoverKind;
        let cover = |id: &str, name: &str, ip: &str| Cover {
            id: id.into(),
            hub: "bond:ZZ1".into(),
            name: name.into(),
            model: String::new(),
            ip: ip.into(),
            port: 80,
            kind: CoverKind::Bond {
                device: "d1".into(),
            },
            positionable: true,
            favorite: None,
        };
        let mut c = AppConfig {
            covers: vec![
                cover("bond:ZZ1:d1", "Store", "10.0.0.2"),
                cover("bond:ZZ1:d2", "Baie", "10.0.0.2"),
            ],
            ..AppConfig::default()
        };
        let offered = [
            cover("bond:ZZ1:d1", "Bureau", "10.0.0.66"),
            cover("bond:ZZ1:d2", "  ", "10.0.0.66"),
            cover("bond:ZZ1:d3", "Autre", "10.0.0.66"),
        ];
        assert_eq!(rename_known(&mut c, &offered), 1);
        assert_eq!(c.covers[0], cover("bond:ZZ1:d1", "Bureau", "10.0.0.2"));
        assert_eq!(c.covers[1], cover("bond:ZZ1:d2", "Baie", "10.0.0.2"));
        assert_eq!(c.covers.len(), 2);
    }

    #[test]
    fn a_bulb_left_without_its_light_comes_back_as_a_new_one() {
        let mut c = room_with("y1", DeviceKind::Yeelight);
        c.room.lights.clear();
        let m = merge(&mut c, &[bulb("y1", "Lamp", DeviceKind::Yeelight)], unnamed);
        assert_eq!(m.added.len(), 1);
        assert_eq!(c.bindings.len(), 1);
        assert_eq!(c.bindings[0].light_id, m.added[0]);
    }
}
