//! The person behind an individual's tax profile: the name in parts, the
//! suffix and the gender, as the BIR keeps them with a personal TIN. They
//! stand beside the registered name, which stays the name every form files.
//! The parts are asked, never made from a registered name.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The suffixes, as the account stores them; `none` is an answer.
pub const NAME_SUFFIXES: [&str; 6] = ["none", "jr", "sr", "i", "ii", "iii"];
pub const GENDERS: [&str; 2] = ["male", "female"];
/// The longest name part the account takes, in bytes after trimming.
pub const MAX_NAME_PART_BYTES: usize = 200;

/// `None` is not answered yet. A middle name and "no middle name" are never
/// both there.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersonDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub middle_name: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_middle_name: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gender: Option<String>,
}

/// No detail reaches a log.
impl std::fmt::Debug for PersonDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PersonDetails(<redacted>)")
    }
}

impl PersonDetails {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The details trimmed, an empty one absent, or the sentence for the
    /// first one that cannot be kept.
    pub fn checked(self) -> Result<Self, String> {
        let trimmed = |value: Option<String>| {
            value
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let person = Self {
            first_name: trimmed(self.first_name),
            middle_name: trimmed(self.middle_name),
            no_middle_name: self.no_middle_name,
            last_name: trimmed(self.last_name),
            name_suffix: trimmed(self.name_suffix),
            gender: trimmed(self.gender),
        };
        for (what, name) in [
            ("first", &person.first_name),
            ("middle", &person.middle_name),
            ("last", &person.last_name),
        ] {
            if name
                .as_ref()
                .is_some_and(|name| name.len() > MAX_NAME_PART_BYTES)
            {
                return Err(format!(
                    "The {what} name can be {MAX_NAME_PART_BYTES} bytes at most."
                ));
            }
        }
        if person.middle_name.is_some() && person.no_middle_name {
            return Err("Give a middle name or say there is none, not both.".to_owned());
        }
        let listed = |value: &Option<String>, list: &[&str]| {
            value.as_deref().is_none_or(|value| list.contains(&value))
        };
        if !listed(&person.name_suffix, &NAME_SUFFIXES) {
            return Err("The suffix must be none, jr, sr, i, ii or iii.".to_owned());
        }
        if !listed(&person.gender, &GENDERS) {
            return Err("The gender must be male or female.".to_owned());
        }
        Ok(person)
    }

    /// The `person` a TIN's claim carries, once every detail is there: the
    /// account takes a whole one or none.
    pub fn claim_json(&self, birth_date: Option<chrono::NaiveDate>) -> Option<Value> {
        if self.middle_name.is_none() && !self.no_middle_name {
            return None;
        }
        Some(json!({
            "first_name": self.first_name.as_ref()?,
            "middle_name": self.middle_name,
            "no_middle_name": self.no_middle_name,
            "last_name": self.last_name.as_ref()?,
            "name_suffix": self.name_suffix.as_ref()?,
            "gender": self.gender.as_ref()?,
            "birth_date": birth_date?.to_string(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person() -> PersonDetails {
        PersonDetails {
            first_name: Some(" Ana Marie ".into()),
            middle_name: Some("Reyes".into()),
            last_name: Some("Santos".into()),
            name_suffix: Some("none".into()),
            gender: Some("female".into()),
            ..Default::default()
        }
    }

    #[test]
    fn details_are_trimmed_checked_and_never_printed() {
        let kept = person().checked().unwrap();
        assert_eq!(kept.first_name.as_deref(), Some("Ana Marie"));
        assert_eq!(format!("{kept:?}"), "PersonDetails(<redacted>)");
        for wrong in [
            PersonDetails {
                no_middle_name: true,
                ..person()
            },
            PersonDetails {
                name_suffix: Some("Jr.".into()),
                ..person()
            },
            PersonDetails {
                gender: Some("x".into()),
                ..person()
            },
            PersonDetails {
                last_name: Some("ñ".repeat(101)),
                ..person()
            },
        ] {
            assert!(wrong.checked().is_err());
        }
        let blank = PersonDetails {
            first_name: Some("  ".into()),
            ..Default::default()
        };
        assert!(blank.checked().unwrap().is_empty());
    }

    #[test]
    fn a_claim_carries_the_whole_person_or_none() {
        let born = chrono::NaiveDate::from_ymd_opt(1990, 1, 15);
        let claim = person().checked().unwrap().claim_json(born).unwrap();
        assert_eq!(
            claim,
            json!({"first_name": "Ana Marie", "middle_name": "Reyes", "no_middle_name": false,
                "last_name": "Santos", "name_suffix": "none", "gender": "female", "birth_date": "1990-01-15"})
        );
        assert!(person().claim_json(None).is_none());
        for part in [
            PersonDetails {
                middle_name: None,
                ..person()
            },
            PersonDetails {
                last_name: None,
                ..person()
            },
            PersonDetails {
                name_suffix: None,
                ..person()
            },
            PersonDetails {
                gender: None,
                ..person()
            },
        ] {
            assert!(part.claim_json(born).is_none());
        }
        let none = PersonDetails {
            middle_name: None,
            no_middle_name: true,
            ..person()
        };
        assert_eq!(none.claim_json(born).unwrap()["middle_name"], Value::Null);
    }
}
