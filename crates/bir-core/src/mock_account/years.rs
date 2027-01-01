//! The forms and the tax facts of each year that an account keeps for its devices (relay-protocol.md, section 9), as the
//! server answers them: its checks, codes and versions. Kept in plaintext and in memory alone.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value, json};

use super::{
    Claim, DETAILS_WRITES_PER_SIGN_IN, DETAILS_WRITES_WINDOW, Request, Response, State, TEST_ROOTS,
    api_error, confirmation_account, is_practice, json_response, per_sign_in, unix_now,
};
use crate::tax_profile::years_online::form_is_kept;

const HEAD_OFFICE: &str = "00000";
const MAX_YEARS: usize = 30;
const FACTS: [(&str, &[&str]); 7] = [
    (
        "tax_classification",
        &[
            "purely_compensation",
            "self_employed",
            "mixed_income",
            "corporation",
            "cooperative_exempt",
            "cooperative_taxable",
            "cooperative_mixed",
            "estate_or_trust",
        ],
    ),
    (
        "income_tax_election",
        &[
            "eight_percent",
            "graduated",
            "graduated_osd",
            "graduated_itemized",
        ],
    ),
    ("eopt_tier", &["micro", "small", "medium", "large"]),
    ("business_start_date", &[]),
    ("line_of_business", &[]),
    ("government_withholding", &[]),
    ("atc_codes", &[]),
];

/// By account, TIN root and branch, and `true` for the facts.
type Key = (String, String, String, bool);

#[derive(Default)]
pub(super) struct YearLists {
    /// The accounts whose person said yes.
    yes: HashSet<String>,
    lists: BTreeMap<Key, List>,
    pub(super) writes: usize,
}

struct List {
    version: i64,
    /// By year. None: taken back with the yes, and not written since.
    years: Option<BTreeMap<u64, Value>>,
    /// Its version when it was taken back last.
    began: i64,
    updated_at: i64,
}

impl YearLists {
    pub(super) fn said_yes(&self, account: &str) -> bool {
        self.yes.contains(account)
    }

    /// The TIN (root and branch) is off the account: its lists are gone.
    pub(super) fn forget(&mut self, account: &str, tin: &str) {
        (self.lists).retain(|(owner, root, branch, _), _| {
            owner != account || format!("{root}{branch}") != tin
        });
    }

    /// Both lists go with the yes, and their versions move on.
    pub(super) fn say(&mut self, account: &str, yes: bool) {
        if yes {
            self.yes.insert(account.to_owned());
            return;
        }
        self.yes.remove(account);
        for ((owner, ..), list) in &mut self.lists {
            if owner == account && list.years.is_some() {
                (list.version, list.years) = (list.version + 1, None);
                list.began = list.version;
            }
        }
    }
}

/// Whether the server offers it to this account, and so names the facts beside `on`.
pub(super) fn offered(state: &State, email: &str) -> bool {
    state.options.year_facts && !is_practice(state, email)
}

/// Whether a row of the account's list says `"year_facts": true`.
pub(super) fn kept(state: &State, claim: &Claim, email: &str) -> bool {
    offered(state, email)
        && state.years.said_yes(&claim.account)
        && state.returns.keeps(&claim.account)
        && !TEST_ROOTS.contains(&claim.root.as_str())
}

fn json_of(list: Option<&List>, facts: bool) -> Value {
    let name = if facts { "facts" } else { "forms" };
    let Some(list) = list else {
        return json!({"version": 0, "began": 0, "updated_at": null, "years": []});
    };
    let years: Vec<Value> = (list.years.iter().flatten())
        .map(|(year, has)| json!({"year": year, name: has}))
        .collect();
    let mut said = json!({"version": list.version, "began": list.began,
        "updated_at": list.updated_at, "years": years});
    if list.years.is_none() {
        said["stopped"] = json!(true);
    }
    said
}

fn bad(code: &str, field: &str) -> Response {
    let error = json!({"code": code, "message": "Not a value of this field."});
    json_response(400, json!({"error": error, "field": field}))
}

fn checked_fact(fact: &str, value: &Value, branch: &str) -> Result<(), Response> {
    let known = FACTS.iter().position(|(name, _)| *name == fact);
    let Some(at) = known else {
        return Err(bad("unknown_field", fact));
    };
    if at < 3 && branch != HEAD_OFFICE {
        return Err(bad("head_office_fact", fact));
    }
    let words = FACTS[at].1;
    let taken = match fact {
        "government_withholding" => value.is_boolean(),
        "atc_codes" => value.as_array().is_some_and(|codes| codes.len() <= 100),
        "line_of_business" => value.as_str().is_some_and(|line| line.len() <= 200),
        "business_start_date" => value.as_str().is_some_and(|date| date.len() == 10),
        _ => value.as_str().is_some_and(|word| words.contains(&word)),
    };
    if taken {
        Ok(())
    } else {
        Err(bad("bad_field", fact))
    }
}

fn checked(
    body: &Value,
    facts: bool,
    branch: &str,
) -> Result<(i64, BTreeMap<u64, Value>), Response> {
    let refused = || {
        api_error(
            400,
            "bad_request",
            "Send a JSON object with version and years.",
        )
    };
    let version = body["version"].as_i64().ok_or_else(refused)?;
    let mut years = BTreeMap::new();
    for year in body["years"].as_array().ok_or_else(refused)? {
        let of = year["year"].as_u64().ok_or_else(refused)?;
        if !(1990..=2100).contains(&of) {
            return Err(bad("bad_field", "year"));
        }
        let has = if facts {
            let mut set: Map<String, Value> =
                year["facts"].as_object().ok_or_else(refused)?.clone();
            set.retain(|_, value| !value.is_null() && *value != json!([]));
            for (fact, value) in &set {
                checked_fact(fact, value, branch)?;
            }
            if set.is_empty() {
                continue;
            }
            json!(set)
        } else {
            let forms = year["forms"].as_array().ok_or_else(refused)?;
            if !(forms.iter()).all(|form| form.as_str().is_some_and(form_is_kept)) {
                return Err(api_error(400, "bad_form", "A form is named by its code."));
            }
            json!(forms)
        };
        if years.insert(of, has).is_some() {
            return Err(bad("bad_field", "year"));
        }
    }
    if years.len() > MAX_YEARS {
        return Err(bad("bad_field", "years"));
    }
    Ok((version, years))
}

/// `GET` and `PUT /api/tax-profiles/{id}/forms` and `…/year-facts`; `None` for another path.
pub(super) fn answer(r: &Request, state: &mut State, path: &str) -> Option<Response> {
    let rest = path.strip_prefix("/api/tax-profiles/")?;
    let (id, facts) = match rest.strip_suffix("/year-facts") {
        Some(id) => (id, true),
        None => (rest.strip_suffix("/forms")?, false),
    };
    Some(answered(r, state, id, facts).unwrap_or_else(|refused| refused))
}

fn answered(r: &Request, state: &mut State, id: &str, facts: bool) -> Result<Response, Response> {
    let (session, account, email) = confirmation_account(r, state)?;
    if r.method == "PUT"
        && let Some(refused) = per_sign_in(
            &mut state.details_writes,
            &session,
            DETAILS_WRITES_PER_SIGN_IN,
            DETAILS_WRITES_WINDOW,
        )
    {
        return Err(refused);
    }
    let claim = (state.claims.iter())
        .find(|claim| claim.id == id && claim.account == account)
        .ok_or_else(|| api_error(404, "not_found", "Not found."))?;
    if !kept(state, claim, &email) {
        let code = if facts {
            "year_facts_off"
        } else {
            "sharing_forms_off"
        };
        return Err(api_error(403, code, "Not kept for this account."));
    }
    let branch = claim.branch.clone();
    let key = (account, claim.root.clone(), branch.clone(), facts);
    if r.method == "GET" {
        return Ok(json_response(
            200,
            json_of(state.years.lists.get(&key), facts),
        ));
    }
    if r.method != "PUT" {
        return Err(api_error(405, "method_not_allowed", "Not here."));
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let (version, years) = checked(&body, facts, &branch)?;
    let there = state.years.lists.get(&key);
    if there.map_or(0, |list| list.version) != version {
        let error =
            json!({"code": "version_conflict", "message": "They changed on another device."});
        return Err(json_response(
            409,
            json!({"error": error, "current": json_of(there, facts)}),
        ));
    }
    let list = List {
        began: there.map_or(0, |list| list.began),
        version: version + 1,
        years: Some(years),
        updated_at: unix_now(),
    };
    let said = json_of(Some(&list), facts);
    state.years.lists.insert(key, list);
    state.years.writes += 1;
    Ok(json_response(200, said))
}
