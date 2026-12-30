//! The data points of a Tuya or Smart Life curtain motor. Its transport
//! lives in the shell, as it does for the bulbs, and its key comes with the
//! same Smart Life import.

use super::{CoverCommand, CoverState, flip, percent};
use crate::device::Masked;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt;
use std::io;

pub const ID_PREFIX: &str = "tuya:";

/// The categories Smart Life files curtain motors and curtain switches
/// under. Its garage door openers are in another, and stay out.
pub const CATEGORIES: [&str; 2] = ["cl", "clkg"];

/// The data points a motor listens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverDps {
    /// `open`, `stop` or `close`.
    pub control: u16,
    /// Where to go, as a percentage of closing.
    #[serde(default)]
    pub target: Option<u16>,
    /// Where it is.
    #[serde(default)]
    pub current: Option<u16>,
}

impl Default for CoverDps {
    fn default() -> Self {
        CoverDps {
            control: 1,
            target: Some(2),
            current: Some(3),
        }
    }
}

impl CoverDps {
    /// The layout from the device's data points and their status codes, as
    /// the Smart Life cloud reports them. `None` for anything that is not a
    /// curtain motor.
    pub fn from_codes(codes: &BTreeMap<u16, String>) -> Option<Self> {
        let find = |name: &str| codes.iter().find(|(_, c)| *c == name).map(|(&dp, _)| dp);
        Some(CoverDps {
            control: find("control")?,
            target: find("percent_control"),
            current: find("percent_state"),
        })
    }

    /// What to write for `command`.
    pub fn command(&self, command: CoverCommand) -> io::Result<Value> {
        let word = |w: &str| json!({ self.control.to_string(): w });
        Ok(match (command, self.target) {
            (CoverCommand::Open, _) => word("open"),
            (CoverCommand::Close, _) => word("close"),
            (CoverCommand::Stop, _) => word("stop"),
            (CoverCommand::Position(p), Some(target)) => json!({ target.to_string(): flip(p) }),
            (CoverCommand::Position(p), None) => word(if p >= 50 { "open" } else { "close" }),
            (CoverCommand::Favorite | CoverCommand::KeepFavorite(_), _) => {
                return Err(super::no_preset());
            }
        })
    }

    /// Where the motor stands, from its status. One that keeps no state of
    /// its own answers with where it was last sent.
    pub fn state(&self, status: &Value) -> CoverState {
        let at = |dp: Option<u16>| {
            dp.and_then(|dp| status.get(dp.to_string()))
                .and_then(percent)
        };
        CoverState {
            position: at(self.current).or_else(|| at(self.target)).map(flip),
            moving: false,
            preset: None,
        }
    }
}

/// A curtain motor imported from the user's Smart Life account, kept with
/// the pairings since it holds its key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TuyaCover {
    /// Tuya device id, as the cloud reports it (no family prefix).
    pub id: String,
    pub name: String,
    pub key: String,
    #[serde(default)]
    pub product: String,
    #[serde(default)]
    pub dps: CoverDps,
}

impl fmt::Debug for TuyaCover {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TuyaCover")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("key", &Masked(&self.key))
            .field("product", &self.product)
            .field("dps", &self.dps)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(pairs: &[(u16, &str)]) -> BTreeMap<u16, String> {
        pairs.iter().map(|&(k, v)| (k, v.to_string())).collect()
    }

    #[test]
    fn a_motor_is_told_by_its_codes() {
        let dps = CoverDps::from_codes(&codes(&[
            (1, "control"),
            (2, "percent_control"),
            (3, "percent_state"),
        ]))
        .unwrap();
        assert_eq!(dps, CoverDps::default());
        let plain = CoverDps::from_codes(&codes(&[(1, "control")])).unwrap();
        assert_eq!(plain.target, None);
        assert!(CoverDps::from_codes(&codes(&[(20, "switch_led")])).is_none());
    }

    #[test]
    fn positions_are_sent_as_closing() {
        let dps = CoverDps::default();
        assert_eq!(
            dps.command(CoverCommand::Open).unwrap(),
            json!({ "1": "open" })
        );
        assert_eq!(
            dps.command(CoverCommand::Position(80)).unwrap(),
            json!({ "2": 20 })
        );
        assert_eq!(dps.state(&json!({ "2": 0, "3": 25 })).position, Some(75));
        assert_eq!(dps.state(&json!({ "2": 10 })).position, Some(90));
        assert_eq!(dps.state(&json!({})).position, None);
    }
}
