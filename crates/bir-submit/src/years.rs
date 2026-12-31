//! The forms and the tax facts of each year of a tax profile, as the account
//! keeps them for its devices (relay-protocol.md, section 9). These are the
//! calls alone: what a list means for the one on the device is the caller's.

use std::collections::BTreeMap;

use reqwest::Method;
use serde_json::{Map, Value, json};

use crate::client::{RawAnswer, Submitter};
use crate::returns::{ERROR_LIMIT, ReturnsError, TIME, is_plain_id};

/// The two lists of a tax profile. Each has a version of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum YearList {
    Forms,
    Facts,
}

impl YearList {
    pub const ALL: [Self; 2] = [Self::Forms, Self::Facts];

    /// The word a device stores it under.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Forms => "forms",
            Self::Facts => "facts",
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Forms => "forms",
            Self::Facts => "year-facts",
        }
    }
}

/// What each year has: a fact with its value, or a form with `true`. A year of
/// forms may be empty; of facts there is none without one.
pub type Years = BTreeMap<u16, BTreeMap<String, Value>>;

/// One list as the account has it.
#[derive(Clone, PartialEq)]
pub struct OnlineYears {
    /// 0 before the first write.
    pub version: i64,
    /// The yes to them was taken back and given again: nothing is there, and
    /// nothing was taken out by another device.
    pub stopped: bool,
    /// The version the list had when it was taken back last, 0 when it never
    /// was: who read an older one last starts anew with it.
    pub began: i64,
    pub years: Years,
}

impl std::fmt::Debug for OnlineYears {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnlineYears")
            .field("version", &self.version)
            .field("stopped", &self.stopped)
            .field("began", &self.began)
            .field("years", &self.years.len())
            .finish()
    }
}

/// What became of a write.
#[derive(Clone, Debug, PartialEq)]
pub enum YearsWritten {
    Saved(OnlineYears),
    /// Another device wrote first: what is there now.
    Changed(OnlineYears),
}

impl OnlineYears {
    fn read(list: YearList, body: &Value) -> Option<Self> {
        let mut years = Years::new();
        for year in body["years"].as_array()? {
            let of = u16::try_from(year["year"].as_u64()?).ok()?;
            let has = match list {
                YearList::Forms => (year["forms"].as_array()?.iter())
                    .map(|form| Some((form.as_str()?.to_owned(), Value::Bool(true))))
                    .collect::<Option<_>>()?,
                YearList::Facts => (year["facts"].as_object()?.iter())
                    .filter(|(_, value)| !value.is_null())
                    .map(|(fact, value)| (fact.clone(), value.clone()))
                    .collect(),
            };
            years.insert(of, has);
        }
        Some(Self {
            version: body["version"].as_i64()?,
            stopped: body["stopped"].as_bool().unwrap_or(false),
            began: body["began"].as_i64().unwrap_or(0),
            years,
        })
    }
}

fn wire(list: YearList, years: &Years) -> Vec<Value> {
    (years.iter())
        .map(|(year, has)| match list {
            YearList::Forms => json!({ "year": year, "forms": has.keys().collect::<Vec<_>>() }),
            YearList::Facts => {
                let facts: Map<String, Value> = has
                    .iter()
                    .map(|(fact, value)| (fact.clone(), value.clone()))
                    .collect();
                json!({ "year": year, "facts": facts })
            }
        })
        .collect()
}

fn path(profile_id: &str, list: YearList) -> Result<String, ReturnsError> {
    match is_plain_id(profile_id) {
        true => Ok(format!("/api/tax-profiles/{profile_id}/{}", list.path())),
        false => Err(ReturnsError::NotFound),
    }
}

impl Submitter {
    /// One list of a tax profile. [`ReturnsError::Off`] where the account does
    /// not keep it.
    pub async fn years_online(
        &self,
        profile_id: &str,
        list: YearList,
    ) -> Result<OnlineYears, ReturnsError> {
        let answer = self
            .years_call(Method::GET, &path(profile_id, list)?, None)
            .await
            .map_err(refused)?;
        OnlineYears::read(list, &answer).ok_or_else(ReturnsError::unreadable)
    }

    /// Replace the whole list at the version it was read at.
    pub async fn save_years_online(
        &self,
        profile_id: &str,
        list: YearList,
        version: i64,
        years: &Years,
    ) -> Result<YearsWritten, ReturnsError> {
        let body = json!({ "version": version, "years": wire(list, years) });
        let read = |body: &Value| OnlineYears::read(list, body);
        let answer = self
            .years_call(Method::PUT, &path(profile_id, list)?, Some(&body))
            .await;
        let written = match answer {
            Ok(body) => read(&body).map(YearsWritten::Saved),
            Err(RawAnswer::Server {
                status: 409, body, ..
            }) => read(&body["current"]).map(YearsWritten::Changed),
            Err(error) => return Err(refused(error)),
        };
        written.ok_or_else(ReturnsError::unreadable)
    }

    async fn years_call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, RawAnswer> {
        self.bearer_send_within(method, path, body, TIME, ERROR_LIMIT)
            .await
    }
}

/// Every `403` of these calls says that the account does not keep the list.
fn refused(answer: RawAnswer) -> ReturnsError {
    match answer {
        RawAnswer::Server { status: 403, .. } => ReturnsError::Off,
        answer => answer.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{Answer, serve, submitter};

    fn years(list: YearList, said: Value) -> OnlineYears {
        OnlineYears::read(list, &said).unwrap()
    }

    #[test]
    fn a_list_is_read_and_written_the_same() {
        let said =
            json!([{"year": 2025, "forms": []}, {"year": 2026, "forms": ["1701Q", "2551Q"]}]);
        let forms = years(
            YearList::Forms,
            json!({"version": 2, "updated_at": 5, "years": said}),
        );
        assert_eq!((forms.version, forms.stopped, forms.began), (2, false, 0));
        assert_eq!(forms.years[&2025].len(), 0);
        assert_eq!(json!(wire(YearList::Forms, &forms.years)), said);

        let said = json!([{"year": 2026, "facts": {"atc_codes": ["WI010"], "eopt_tier": "small"}}]);
        let facts = years(YearList::Facts, json!({"version": 1, "years": said}));
        assert_eq!(json!(wire(YearList::Facts, &facts.years)), said);

        let gone = json!({"version": 4, "years": [], "stopped": true, "began": 4});
        let gone = years(YearList::Facts, gone);
        assert_eq!((gone.stopped, gone.began), (true, 4));
        assert_eq!(
            OnlineYears::read(YearList::Facts, &json!({"version": 1})),
            None
        );
    }

    #[tokio::test]
    async fn a_conflict_brings_what_is_there_and_a_403_says_off() {
        let current = json!({"version": 3, "updated_at": 5, "years": [{"year": 2026, "facts": {"eopt_tier": "micro"}}]});
        let (url, _) = serve(move |asked| match asked.method.as_str() {
            "PUT" => Answer::json(
                409,
                &json!({"error": {"code": "version_conflict"}, "current": current}),
            ),
            _ => Answer::json(403, &json!({"error": {"code": "year_facts_off"}})),
        });
        let account = submitter(&url, true, vec![]);
        let written = account
            .save_years_online("row-1", YearList::Facts, 2, &Years::new())
            .await
            .unwrap();
        let YearsWritten::Changed(there) = written else {
            panic!("another device wrote first")
        };
        assert_eq!(there.version, 3);
        assert_eq!(there.years[&2026]["eopt_tier"], "micro");
        let off = account.years_online("row-1", YearList::Facts).await;
        assert!(matches!(off, Err(ReturnsError::Off)));
        let other = account.years_online("../me", YearList::Forms).await;
        assert!(matches!(other, Err(ReturnsError::NotFound)));
    }
}
