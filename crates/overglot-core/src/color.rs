use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

/// An 8-bit RGBA color, serialized as `#RRGGBBAA` in configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub [u8; 4]);

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ColorError {
    #[error("color must be 6 or 8 hex digits, optionally prefixed with #")]
    InvalidLength,
    #[error("color contains a non-hex character")]
    InvalidChar,
}

impl Rgba {
    pub fn from_hex(value: &str) -> Result<Self, ColorError> {
        let digits = value.strip_prefix('#').unwrap_or(value);
        if digits.len() != 6 && digits.len() != 8 {
            return Err(ColorError::InvalidLength);
        }
        let mut bytes = [0u8; 4];
        let count = digits.len() / 2;
        for i in 0..count {
            let pair = &digits[i * 2..i * 2 + 2];
            bytes[i] = u8::from_str_radix(pair, 16).map_err(|_| ColorError::InvalidChar)?;
        }
        if count == 3 {
            bytes[3] = 255;
        }
        Ok(Self(bytes))
    }

    pub fn to_hex(self) -> String {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            self.0[0], self.0[1], self.0[2], self.0[3]
        )
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for Rgba {
    type Err = ColorError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_hex(s)
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::from_hex(&value).map_err(serde::de::Error::custom)
    }
}
