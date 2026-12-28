//! The two small values a saved return carries for its rows and typed texts.
//!
//! Both are part of the JSON of saved 2550Q and 1601FQ returns, so their written
//! shape and the words of their refusals stay as they are.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, de};

const MAX_LEN: usize = 255;

/// The name of one repeated row. It stays with the row through edits, saves and
/// re-ordering; it is never the row's position.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct StableInstanceId(String);

impl StableInstanceId {
    pub fn parse(value: impl Into<String>) -> Result<Self, StableInstanceIdError> {
        let value = value.into();
        check(&value)?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StableInstanceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for StableInstanceId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(de::Error::custom)
    }
}

fn check(value: &str) -> Result<(), StableInstanceIdError> {
    if value.is_empty() {
        return Err(StableInstanceIdError::Empty);
    }
    if value.len() > MAX_LEN {
        return Err(StableInstanceIdError::TooLong);
    }
    let bytes = value.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        || !bytes.last().is_some_and(u8::is_ascii_alphanumeric)
    {
        return Err(StableInstanceIdError::InvalidBoundary);
    }
    for (index, character) in value.char_indices() {
        let valid =
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':' | '/');
        if !valid {
            return Err(StableInstanceIdError::InvalidCharacter { index, character });
        }
    }
    Ok(())
}

/// Why a text cannot name a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StableInstanceIdError {
    Empty,
    TooLong,
    InvalidCharacter { index: usize, character: char },
    InvalidBoundary,
}

impl fmt::Display for StableInstanceIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("stable instance ID ")?;
        match self {
            Self::Empty => write!(formatter, "must not be empty"),
            Self::TooLong => write!(formatter, "must be no longer than {MAX_LEN} bytes"),
            Self::InvalidCharacter { index, character } => write!(
                formatter,
                "contains invalid character {character:?} at byte {index}"
            ),
            Self::InvalidBoundary => write!(
                formatter,
                "must start and end with an ASCII letter or digit"
            ),
        }
    }
}

impl std::error::Error for StableInstanceIdError {}

/// The exact text of one box.
///
/// `Absent` means the box had no text to keep. `Text("")` is a box that was
/// there and blank; the two are not the same.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "state",
    content = "text",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum RawValue {
    Absent,
    Text(String),
}

impl RawValue {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Absent => None,
            Self::Text(value) => Some(value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Which texts may name a row, and the exact words of each refusal.
    #[test]
    fn row_names_are_taken_or_refused_with_fixed_words() {
        let long = "a".repeat(255);
        for text in [
            "row-00000000000000000001",
            "a",
            "a_b.c:d/e-f",
            long.as_str(),
        ] {
            assert_eq!(StableInstanceId::parse(text).unwrap().as_str(), text);
        }
        let too_long = "a".repeat(256);
        for (text, words) in [
            (
                too_long.as_str(),
                "stable instance ID must be no longer than 255 bytes",
            ),
            ("", "stable instance ID must not be empty"),
            (
                "-row",
                "stable instance ID must start and end with an ASCII letter or digit",
            ),
            (
                "row-",
                "stable instance ID must start and end with an ASCII letter or digit",
            ),
            (
                "row 1",
                "stable instance ID contains invalid character ' ' at byte 3",
            ),
            (
                "row\n1",
                "stable instance ID contains invalid character '\\n' at byte 3",
            ),
            (
                "rów1",
                "stable instance ID contains invalid character 'ó' at byte 1",
            ),
            (
                "ñ",
                "stable instance ID must start and end with an ASCII letter or digit",
            ),
        ] {
            let refused = StableInstanceId::parse(text).unwrap_err();
            assert_eq!(refused.to_string(), words, "{text:?}");
        }
    }

    #[test]
    fn a_row_name_is_saved_as_a_bare_text_and_checked_when_read() {
        let id = StableInstanceId::parse("row-00000000000000000001").unwrap();
        assert_eq!(
            serde_json::to_string(&id).unwrap(),
            "\"row-00000000000000000001\""
        );
        let refused = serde_json::from_value::<StableInstanceId>(json!("row 1")).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "stable instance ID contains invalid character ' ' at byte 3"
        );
    }

    #[test]
    fn a_kept_text_has_two_saved_shapes_and_no_other() {
        for (value, saved) in [
            (RawValue::Absent, json!({"state": "absent"})),
            (
                RawValue::Text(String::new()),
                json!({"state": "text", "text": ""}),
            ),
            (
                RawValue::Text(" 1,0 ".to_string()),
                json!({"state": "text", "text": " 1,0 "}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&value).unwrap(), saved);
            assert_eq!(serde_json::from_value::<RawValue>(saved).unwrap(), value);
        }
        for (other, words) in [
            (json!({"state": "text"}), "missing field `text`"),
            (
                json!({"state": "Text", "text": ""}),
                "unknown variant `Text`, expected `absent` or `text`",
            ),
            (
                json!({"state": "text", "text": "", "extra": 1}),
                "invalid value: string \"extra\", expected \"state\" or \"text\"",
            ),
            (
                json!("text"),
                "invalid type: string \"text\", expected adjacently tagged enum RawValue",
            ),
        ] {
            let refused = serde_json::from_value::<RawValue>(other).unwrap_err();
            assert_eq!(refused.to_string(), words);
        }
    }
}
