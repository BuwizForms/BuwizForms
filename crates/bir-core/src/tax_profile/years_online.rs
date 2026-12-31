//! The forms and the tax facts of each year on every device of an account: how
//! a list of the account and the one here come together, and how a fact is
//! named between them (relay-protocol.md, section 9).
//!
//! A list is compared with the one read last. What changed on one side only
//! holds, taking out included. A fact that changed on both sides to different
//! values stays as it is on each, and waits for the person.

use std::collections::BTreeSet;

use bir_submit::{YearList, Years};
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};

use super::{Fact, YearFacts};
use crate::forms::agent::AgentFormKind;
use crate::profile::{EoptTier, IncomeTaxElection, TaxClassification};

/// A year and its fact, or its form.
pub type YearKey = (u16, String);

/// The account keeps at most this many years of a list.
const MOST_YEARS: usize = 30;

/// What this device knows of one list of the account.
#[derive(Clone, Default, PartialEq)]
pub struct KnownYears {
    pub version: i64,
    pub years: Years,
    /// Different here and there: neither is written until the person chose.
    pub open: BTreeSet<YearKey>,
    /// A filed return fixes them here, and the account was told so. It is told
    /// once: another device may have filed with the other choice.
    pub told: BTreeSet<YearKey>,
}

impl std::fmt::Debug for KnownYears {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KnownYears")
            .field("version", &self.version)
            .field("years", &self.years.len())
            .field("open", &self.open)
            .field("told", &self.told)
            .finish_non_exhaustive()
    }
}

/// The list as it is on this device.
#[derive(Clone, Default, PartialEq)]
pub struct YearsHere {
    pub years: Years,
    /// What the account does not take, or what this app cannot read of it: it
    /// stays as it is on either side.
    pub apart: BTreeSet<YearKey>,
    /// A filed return stands on it, and the account has another value.
    pub fixed: BTreeSet<YearKey>,
}

impl std::fmt::Debug for YearsHere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YearsHere")
            .field("years", &self.years.len())
            .field("apart", &self.apart)
            .field("fixed", &self.fixed)
            .finish_non_exhaustive()
    }
}

/// Both lists after they met.
#[derive(Clone, Default, PartialEq)]
pub struct Met {
    pub here: Years,
    pub online: Years,
    pub open: BTreeSet<YearKey>,
    pub told: BTreeSet<YearKey>,
}

impl std::fmt::Debug for Met {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Met")
            .field("here", &self.here.len())
            .field("online", &self.online.len())
            .field("open", &self.open)
            .field("told", &self.told)
            .finish_non_exhaustive()
    }
}

pub(crate) fn value<'a>(years: &'a Years, (year, name): &YearKey) -> Option<&'a Value> {
    years.get(year)?.get(name)
}

pub(crate) fn put(years: &mut Years, (year, name): &YearKey, value: Option<&Value>) {
    match value {
        Some(value) => {
            let has = years.entry(*year).or_default();
            has.insert(name.clone(), value.clone());
        }
        None => {
            if let Some(has) = years.get_mut(year) {
                has.remove(name);
            }
        }
    }
}

/// How the list here and the one of the account stand together. `known` is the
/// account's list as this device read it last, `None` where it never did.
pub fn meet(list: YearList, known: Option<&KnownYears>, here: &YearsHere, online: &Years) -> Met {
    let empty = KnownYears::default();
    let last = known.unwrap_or(&empty);
    let mut met = Met {
        here: here.years.clone(),
        online: online.clone(),
        open: BTreeSet::new(),
        told: last.told.clone(),
    };
    let keys: BTreeSet<YearKey> = [&here.years, online, &last.years]
        .into_iter()
        .flat_map(|years| {
            (years.iter()).flat_map(|(year, has)| has.keys().map(|name| (*year, name.clone())))
        })
        .collect();
    for key in &keys {
        let (mine, theirs) = (value(&here.years, key), value(online, key));
        let before = value(&last.years, key);
        if mine == theirs || here.apart.contains(key) {
            continue;
        }
        if last.open.contains(key) {
            met.open.insert(key.clone());
            continue;
        }
        let first = known.is_none();
        // One that is only on one side at the first meeting is news to the other.
        let changed_here = if first {
            theirs.is_none()
        } else {
            theirs == before
        };
        let changed_there = if first {
            mine.is_none()
        } else {
            mine == before
        };
        if changed_here {
            put(&mut met.online, key, mine);
        } else if here.fixed.contains(key) && !last.told.contains(key) {
            put(&mut met.online, key, mine);
            met.told.insert(key.clone());
        } else if changed_there && !here.fixed.contains(key) {
            put(&mut met.here, key, theirs);
        } else {
            met.open.insert(key.clone());
        }
    }
    match list {
        // A year without a fact is not in the list.
        YearList::Facts => {
            met.here.retain(|_, has| !has.is_empty());
            met.online.retain(|_, has| !has.is_empty());
        }
        // A year is never taken out: it is on both once it is on one.
        YearList::Forms => {
            for year in here.years.keys() {
                met.online.entry(*year).or_default();
            }
            for year in online.keys() {
                met.here.entry(*year).or_default();
            }
        }
    }
    // The oldest that are only here stay here.
    while met.online.len() > MOST_YEARS {
        let only_here = met.online.keys().find(|year| !online.contains_key(year));
        let Some(year) = only_here.copied() else {
            break;
        };
        met.online.remove(&year);
    }
    met
}

/// The forms the account takes in a list: those that are filed with the BIR,
/// so not the certificate 2307.
pub fn form_is_kept(code: &str) -> bool {
    code != "2307" && AgentFormKind::from_code(code).is_some_and(|kind| kind.form_code() == code)
}

const CLASSIFICATIONS: [(TaxClassification, &str); 8] = [
    (TaxClassification::PurelyCompensation, "purely_compensation"),
    (TaxClassification::SelfEmployed, "self_employed"),
    (TaxClassification::MixedIncome, "mixed_income"),
    (TaxClassification::Corporation, "corporation"),
    (TaxClassification::CooperativeExempt, "cooperative_exempt"),
    (TaxClassification::CooperativeTaxable, "cooperative_taxable"),
    (TaxClassification::CooperativeMixed, "cooperative_mixed"),
    (TaxClassification::EstateOrTrust, "estate_or_trust"),
];
const ELECTIONS: [(IncomeTaxElection, &str); 4] = [
    (IncomeTaxElection::EightPercent, "eight_percent"),
    (IncomeTaxElection::GraduatedUnspecified, "graduated"),
    (IncomeTaxElection::GraduatedOsd, "graduated_osd"),
    (IncomeTaxElection::GraduatedItemized, "graduated_itemized"),
];
const TIERS: [(EoptTier, &str); 4] = [
    (EoptTier::Micro, "micro"),
    (EoptTier::Small, "small"),
    (EoptTier::Medium, "medium"),
    (EoptTier::Large, "large"),
];
const DATE: &str = "%Y-%m-%d";
const LINE_BYTES: usize = 200;
const MOST_CODES: usize = 100;

fn word_of<T: PartialEq>(words: &[(T, &'static str)], value: &T) -> Option<Value> {
    let (_, word) = words.iter().find(|(known, _)| known == value)?;
    Some(json!(word))
}

fn of_word<T: Clone>(words: &[(T, &'static str)], value: &Value) -> Option<T> {
    let word = value.as_str()?;
    let (known, _) = words.iter().find(|(_, known)| *known == word)?;
    Some(known.clone())
}

/// The facts of a year, with those of the taxpayer as a whole on its head
/// office alone.
pub fn facts_kept(head_office: bool) -> &'static [Fact] {
    const ALL: [Fact; 7] = [
        Fact::TaxClassification,
        Fact::IncomeTaxElection,
        Fact::EoptTier,
        Fact::BusinessStartDate,
        Fact::LineOfBusiness,
        Fact::IsGovernmentWithholdingEntity,
        Fact::AtcCodes,
    ];
    match head_office {
        true => &ALL,
        false => &ALL[3..],
    }
}

/// The account's name of a fact.
pub fn fact_name(fact: Fact) -> &'static str {
    match fact {
        Fact::IsGovernmentWithholdingEntity => "government_withholding",
        fact => fact.key(),
    }
}

/// A fact as the account writes it: `Ok(None)` where it is not set, `Err` where
/// the account does not take the value.
pub(crate) fn fact_online(facts: &YearFacts, fact: Fact) -> Result<Option<Value>, ()> {
    if !facts.is_set(fact) {
        return Ok(None);
    }
    let taken = match fact {
        Fact::BirthDate => None,
        Fact::TaxClassification => {
            (facts.tax_classification.as_ref()).and_then(|value| word_of(&CLASSIFICATIONS, value))
        }
        Fact::IncomeTaxElection => {
            (facts.income_tax_election.as_ref()).and_then(|value| word_of(&ELECTIONS, value))
        }
        Fact::EoptTier => facts
            .eopt_tier
            .as_ref()
            .and_then(|value| word_of(&TIERS, value)),
        Fact::BusinessStartDate => (facts.business_start_date)
            .filter(|date| (1900..=9999).contains(&date.year()))
            .map(|date| json!(date.format(DATE).to_string())),
        Fact::LineOfBusiness => (facts.line_of_business.as_deref())
            .map(str::trim)
            .filter(|line| line.len() <= LINE_BYTES && !line.chars().any(char::is_control))
            .map(|line| json!(line)),
        Fact::IsGovernmentWithholdingEntity => {
            facts.is_government_withholding_entity.map(|yes| json!(yes))
        }
        Fact::AtcCodes => {
            let codes: BTreeSet<&str> = facts.atc_codes.iter().map(String::as_str).collect();
            let is_code = |code: &&str| {
                (3..=8).contains(&code.len())
                    && (code.bytes()).all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            };
            (codes.len() <= MOST_CODES && codes.iter().all(is_code)).then(|| json!(codes))
        }
    };
    taken.map(Some).ok_or(())
}

/// Put the account's value of a fact into `facts`; `false` where this app cannot
/// read it.
pub fn take_fact(facts: &mut YearFacts, fact: Fact, value: Option<&Value>) -> bool {
    /// Not set, or read; `None` for a value that cannot be read.
    fn read<T>(value: Option<&Value>, read: impl Fn(&Value) -> Option<T>) -> Option<Option<T>> {
        match value {
            None => Some(None),
            Some(value) => read(value).map(Some),
        }
    }
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let date = |value: &Value| NaiveDate::parse_from_str(value.as_str()?, DATE).ok();
    let codes = |value: &Value| {
        let codes = value.as_array()?.iter();
        codes.map(text).collect::<Option<Vec<String>>>()
    };
    let taken = match fact {
        Fact::BirthDate => None,
        Fact::TaxClassification => read(value, |value| of_word(&CLASSIFICATIONS, value))
            .map(|value| facts.tax_classification = value),
        Fact::IncomeTaxElection => read(value, |value| of_word(&ELECTIONS, value)).map(|value| {
            facts.election_source = value.as_ref().map(|_| "Tax profile".to_owned());
            facts.income_tax_election = value;
        }),
        Fact::EoptTier => {
            read(value, |value| of_word(&TIERS, value)).map(|value| facts.eopt_tier = value)
        }
        Fact::BusinessStartDate => read(value, date).map(|value| facts.business_start_date = value),
        Fact::LineOfBusiness => read(value, text).map(|value| facts.line_of_business = value),
        Fact::IsGovernmentWithholdingEntity => {
            read(value, Value::as_bool).map(|value| facts.is_government_withholding_entity = value)
        }
        Fact::AtcCodes => {
            read(value, codes).map(|value| facts.atc_codes = value.unwrap_or_default())
        }
    };
    taken.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn years(said: Value) -> Years {
        serde_json::from_value(said).unwrap()
    }

    fn here(said: Value) -> YearsHere {
        YearsHere {
            years: years(said),
            ..YearsHere::default()
        }
    }

    fn known(said: Value) -> KnownYears {
        KnownYears {
            version: 1,
            years: years(said),
            ..KnownYears::default()
        }
    }

    fn tier() -> YearKey {
        (2026, "eopt_tier".to_owned())
    }

    fn facts(known: Option<&KnownYears>, mine: Value, theirs: Value) -> Met {
        meet(YearList::Facts, known, &here(mine), &years(theirs))
    }

    #[test]
    fn at_the_first_meeting_each_side_gets_what_it_lacks() {
        let met = facts(
            None,
            json!({"2026": {"eopt_tier": "small", "atc_codes": ["WI010"]}}),
            json!({"2025": {"eopt_tier": "micro"}, "2026": {"atc_codes": ["WI010"]}}),
        );
        let both = years(json!({
            "2025": {"eopt_tier": "micro"},
            "2026": {"eopt_tier": "small", "atc_codes": ["WI010"]}
        }));
        assert_eq!((&met.here, &met.online), (&both, &both));
        assert!(met.open.is_empty());
    }

    #[test]
    fn a_fact_that_differs_stays_on_each_side_until_the_person_chose() {
        let (small, micro) = (
            json!({"2026": {"eopt_tier": "small"}}),
            json!({"2026": {"eopt_tier": "micro"}}),
        );
        let met = facts(None, small.clone(), micro.clone());
        assert_eq!(
            (met.here, met.online),
            (years(small.clone()), years(micro.clone()))
        );
        assert_eq!(met.open, [tier()].into());
        // At the next check too: here it is not a change of this device.
        let known = KnownYears {
            open: met.open,
            ..known(micro.clone())
        };
        let met = facts(Some(&known), small, micro.clone());
        assert_eq!(
            (met.online, met.open),
            (years(micro.clone()), [tier()].into())
        );
        // The person set the same value here: nothing is left to ask.
        let met = facts(Some(&known), micro.clone(), micro);
        assert!(met.open.is_empty());
    }

    #[test]
    fn what_changed_on_one_side_holds_a_fact_taken_out_too() {
        let small = json!({"2026": {"eopt_tier": "small"}});
        let last = known(small.clone());
        let taken_out = facts(Some(&last), small.clone(), json!({}));
        assert_eq!(
            (taken_out.here, taken_out.online),
            (Years::new(), Years::new())
        );
        let taken_out = facts(Some(&last), json!({}), small.clone());
        assert_eq!(
            (taken_out.here, taken_out.online),
            (Years::new(), Years::new())
        );
        let large = json!({"2026": {"eopt_tier": "large"}});
        let met = facts(Some(&last), small, large.clone());
        assert_eq!((met.here, met.online), (years(large.clone()), years(large)));
        assert!(met.open.is_empty());
    }

    #[test]
    fn what_changed_on_both_sides_waits() {
        let last = known(json!({"2026": {"eopt_tier": "small"}}));
        let met = facts(
            Some(&last),
            json!({"2026": {"eopt_tier": "micro"}}),
            json!({"2026": {"eopt_tier": "large"}}),
        );
        assert_eq!(met.open, [tier()].into());
        // Also where one side took it out.
        let met = facts(
            Some(&last),
            json!({"2026": {"eopt_tier": "micro"}}),
            json!({}),
        );
        assert_eq!(met.open, [tier()].into());
    }

    #[test]
    fn a_choice_that_a_filed_return_carries_goes_back_to_the_account_once() {
        let choice: YearKey = (2026, "income_tax_election".to_owned());
        let eight = json!({"2026": {"income_tax_election": "eight_percent"}});
        let graduated = json!({"2026": {"income_tax_election": "graduated"}});
        let mine = YearsHere {
            fixed: [choice.clone()].into(),
            ..here(eight.clone())
        };
        let last = known(json!({}));
        let met = meet(
            YearList::Facts,
            Some(&last),
            &mine,
            &years(graduated.clone()),
        );
        assert_eq!(
            (met.here, met.online),
            (years(eight.clone()), years(eight.clone()))
        );
        // Another device has a filed return with the other choice, and says so.
        let told = KnownYears {
            told: met.told,
            ..known(eight)
        };
        let met = meet(
            YearList::Facts,
            Some(&told),
            &mine,
            &years(graduated.clone()),
        );
        assert_eq!(met.online, years(graduated));
        assert_eq!(met.open, [choice].into());
    }

    #[test]
    fn a_value_the_other_side_does_not_take_stays_where_it_is() {
        let mine = YearsHere {
            apart: [tier()].into(),
            ..here(json!({}))
        };
        let theirs = years(json!({"2026": {"eopt_tier": "enormous"}}));
        let met = meet(YearList::Facts, None, &mine, &theirs);
        assert_eq!((met.here, met.online), (Years::new(), theirs));
    }

    #[test]
    fn forms_come_together_and_a_year_is_never_taken_out() {
        let mine = here(json!({"2024": {}, "2026": {"1701Q": true, "2551Q": true}}));
        let theirs = years(json!({"2025": {}, "2026": {"1701A": true}}));
        let met = meet(YearList::Forms, None, &mine, &theirs);
        let both = years(json!({
            "2024": {}, "2025": {}, "2026": {"1701A": true, "1701Q": true, "2551Q": true}
        }));
        assert_eq!((&met.here, &met.online), (&both, &both));
        // One form is taken out here, another one there.
        let last = KnownYears {
            years: both,
            ..KnownYears::default()
        };
        let mine = here(json!({"2024": {}, "2025": {}, "2026": {"1701A": true, "1701Q": true}}));
        let theirs = years(json!({"2024": {}, "2026": {"1701A": true, "2551Q": true}}));
        let met = meet(YearList::Forms, Some(&last), &mine, &theirs);
        let left = years(json!({"2024": {}, "2025": {}, "2026": {"1701A": true}}));
        assert_eq!((met.here, met.online), (left.clone(), left));
        assert!(met.open.is_empty());
    }

    #[test]
    fn the_account_gets_the_newest_thirty_years() {
        let all: Years = (1995..=2030)
            .map(|year| (year, Default::default()))
            .collect();
        let mine = YearsHere {
            years: all.clone(),
            ..YearsHere::default()
        };
        let met = meet(YearList::Forms, None, &mine, &Years::new());
        assert_eq!(met.here, all);
        assert_eq!(
            met.online.keys().copied().collect::<Vec<_>>(),
            (2001..=2030).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_fact_has_the_same_value_after_the_way_to_the_account_and_back() {
        let set = YearFacts {
            tax_classification: Some(TaxClassification::MixedIncome),
            income_tax_election: Some(IncomeTaxElection::GraduatedOsd),
            election_source: Some("Tax profile".to_owned()),
            eopt_tier: Some(EoptTier::Micro),
            business_start_date: NaiveDate::from_ymd_opt(2010, 1, 31),
            line_of_business: Some("Retail".to_owned()),
            is_government_withholding_entity: Some(false),
            atc_codes: vec!["WI010".to_owned(), "WI011".to_owned()],
        };
        let mut read = YearFacts::default();
        for fact in facts_kept(true) {
            let online = fact_online(&set, *fact).unwrap();
            assert!(online.is_some(), "{fact:?}");
            assert!(take_fact(&mut read, *fact, online.as_ref()));
        }
        assert!(read == set);
        for fact in facts_kept(true) {
            assert!(take_fact(&mut read, *fact, None));
            assert_eq!(fact_online(&read, *fact), Ok(None));
            assert!(!take_fact(&mut read, *fact, Some(&json!({"new": 1}))));
        }
    }

    #[test]
    fn what_the_account_does_not_take_is_not_sent() {
        let long = YearFacts {
            line_of_business: Some("x".repeat(201)),
            atc_codes: vec!["not a code".to_owned()],
            business_start_date: NaiveDate::from_ymd_opt(1899, 12, 31),
            ..YearFacts::default()
        };
        for fact in [
            Fact::LineOfBusiness,
            Fact::AtcCodes,
            Fact::BusinessStartDate,
        ] {
            assert_eq!(fact_online(&long, fact), Err(()));
        }
        assert!(form_is_kept("1701Q"));
        assert!(!form_is_kept("2307"));
        assert!(!form_is_kept("1701Qv2018"));
    }
}
