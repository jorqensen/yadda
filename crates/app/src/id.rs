//! Ids of snippets and folders: random (UUID version 4), so they stay unique when libraries
//! from different PCs come together.

use std::fmt;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Id(u128);

impl Id {
    pub fn random() -> Self {
        Self::from_random(yadda_win::random_u128())
    }

    /// Sets the bits that mark a version 4 UUID.
    fn from_random(bits: u128) -> Self {
        Self(bits & !(0xf << 76) & !(0b11 << 62) | (4 << 76) | (0b10 << 62))
    }

    /// Half of the id: enough to tell elements in the UI apart.
    pub fn short(self) -> u64 {
        self.0 as u64
    }

    fn parse(text: &str) -> Option<Self> {
        let hex = text.replace('-', "");
        if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u128::from_str_radix(&hex, 16).ok().map(Self)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let hex = format!("{:032x}", self.0);
        let (a, b, c, d, e) = (
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..],
        );
        write!(f, "{a}-{b}-{c}-{d}-{e}")
    }
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| D::Error::custom(format!("'{text}' isn't a UUID")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marked_as_version_4() {
        assert_eq!(
            Id::from_random(u128::MAX).to_string(),
            "ffffffff-ffff-4fff-bfff-ffffffffffff"
        );
        assert_eq!(
            Id::from_random(0).to_string(),
            "00000000-0000-4000-8000-000000000000"
        );
        assert_ne!(Id::random(), Id::random());
    }

    #[test]
    fn round_trips_as_text() {
        let id = Id::random();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{id}\""));
        assert_eq!(serde_json::from_str::<Id>(&json).unwrap(), id);
    }

    #[test]
    fn rejects_other_text() {
        for bad in [
            "7",
            "\"\"",
            "\"7\"",
            "\"+0000000-0000-4000-8000-000000000000\"",
        ] {
            assert!(serde_json::from_str::<Id>(bad).is_err(), "{bad}");
        }
    }
}
