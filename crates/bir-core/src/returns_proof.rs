//! Whether a return that another account filed for the owner of its TIN is the
//! one the BIR has. The server proved the file alone; the boxes are the other
//! account's word. So this app works the return out again, writes its file and
//! compares every byte.

use serde::Deserialize;
use serde_json::Value;

use crate::filings::ReturnName;
use crate::forms::agent::AgentFormKind;
use crate::forms::queueable::QueueableForm;
use crate::forms::{Form1601CDraft, Form2551QDraft};

/// `saved`, a filed return with its file, as this app works it out. `None` when
/// it is not the return of its file.
pub fn proved(kind: AgentFormKind, saved: &Value) -> Option<Value> {
    let file = saved["submitted_payload"].as_str()?;
    let name = saved["submission_filename"].as_str();
    let mut saved = saved.clone();
    if kind.form_code() == "2550Q" && saved["date_filed"].is_null() {
        // Its file ends with the day it was made, which only the file has then.
        let day = file.rsplit_once("<dateFiled>")?.1.split('<').next()?;
        let day = crate::forms::form_2550q::Form2550QDate::parse_filed_date(day).ok()?;
        saved["date_filed"] = serde_json::to_value(day).ok()?;
    }
    if kind.form_code() == "1702MX" && !amounts_are_as_typed(&saved) {
        return None;
    }
    let (mut worked_out, written, named) = written(kind, &saved)?;
    let version = |name: &str| {
        bir_submit::client::FileName::parse(crate::transport::iaf_basename(name))
            .map(|name| name.form)
    };
    // The server names the TIN, the form and the period, where it knows them.
    let same_name = name.is_none_or(|name| {
        let of = |name: &str| ReturnName::of_file(name).zip(version(name));
        of(name).is_some() && of(name) == of(&named)
    });
    if !same_name || written != file {
        return None;
    }
    worked_out["updated_at"] = saved["updated_at"].clone();
    Some(worked_out)
}

/// 1702-MX keeps an amount beside the text it was typed as. Its page shows the
/// text and its file holds the amount alone, so the two must say the same.
fn amounts_are_as_typed(value: &Value) -> bool {
    match value {
        Value::Object(fields) => {
            let typed = fields.get("raw").and_then(Value::as_str);
            let amount = (fields.get("amount").map(|amount| (amount, 1.0)))
                .or_else(|| fields.get("hundredths").map(|amount| (amount, 100.0)));
            if let (Some(typed), Some((amount, parts))) = (typed, amount) {
                let digits: String = (typed.chars())
                    .filter(|letter| !matches!(letter, ',' | '(' | ')' | ' ' | '%'))
                    .collect();
                let sign = if typed.trim().starts_with('(') {
                    -1.0
                } else {
                    1.0
                };
                let says = match digits.is_empty() {
                    true => Some(0.0),
                    false => digits.parse::<f64>().ok(),
                };
                let is = amount.as_f64().unwrap_or(0.0);
                return says.is_some_and(|says| (says * sign * parts - is).abs() < 0.001);
            }
            fields.values().all(amounts_are_as_typed)
        }
        Value::Array(items) => items.iter().all(amounts_are_as_typed),
        _ => true,
    }
}

/// The file this app writes of `saved`, whatever its own check says of it.
pub fn file_of(kind: AgentFormKind, saved: &Value) -> Option<String> {
    written(kind, saved).map(|(_, file, _)| file)
}

/// The return worked out again, its file and the file's name.
fn written(kind: AgentFormKind, saved: &Value) -> Option<(Value, String, String)> {
    fn queueable<F: QueueableForm>(saved: &Value) -> Option<(Value, String, String)> {
        let mut form = F::deserialize(saved).ok()?;
        form.compute();
        let file = form.official_file().ok()?;
        let name = form.submission_filename();
        Some((serde_json::to_value(form).ok()?, file, name))
    }
    match kind {
        AgentFormKind::Form1601C => {
            let mut form: Form1601CDraft = serde_json::from_value(saved.clone()).ok()?;
            form.compute();
            let file = form.official_file().ok()?;
            let name = form.default_submission_filename();
            Some((serde_json::to_value(form).ok()?, file, name))
        }
        AgentFormKind::Form2551Q => {
            let mut form: Form2551QDraft = serde_json::from_value(saved.clone()).ok()?;
            form.recompute(None);
            let file = form.official_file().ok()?;
            let name = form.default_submission_filename();
            Some((serde_json::to_value(form).ok()?, file, name))
        }
        AgentFormKind::Queueable(kind) => {
            crate::with_queueable_kind!(kind, F => queueable::<F>(saved))
        }
    }
}

/// The filled boxes of a sent file in its own order, by the words of the form:
/// what is shown of a return that is not proved.
pub fn boxes_of_file(kind: AgentFormKind, file: &str) -> Vec<(String, String)> {
    let form = kind.definition();
    let read = crate::bir_xml::parse_bir_xml_encoded_occurrences_checked(file);
    let mut boxes = Vec::new();
    for found in read.unwrap_or_default() {
        let value =
            crate::bir_xml::decode_bir_value(&found.encoded_value).unwrap_or(found.encoded_value);
        let value = value.trim();
        if value.is_empty() || value == "false" {
            continue;
        }
        let numbered = format!("{}#occurrence-{}", found.field_id, found.occurrence);
        let known = form
            .box_def(&found.field_id)
            .or_else(|| form.box_def(&numbered));
        // A box the form does not show the person is the program's own.
        let Some(known) = known.filter(|known| known.required != "hidden") else {
            continue;
        };
        let value = if value == "true" { "Yes" } else { value };
        boxes.push((known.label.clone(), value.to_owned()));
    }
    boxes
}

/// The boxes a form's file does not hold, by the start of their name in the
/// saved return, in the words of the page. `tests/sample_payloads` finds them
/// by changing every box.
const NOT_IN_FILE: &[(&[&str], &str, &str)] = &[
    (
        &[
            "0605", "0619E", "0619F", "1701", "1701Q", "1702MX", "1702RT",
        ],
        "/payment_details/",
        "the payment details",
    ),
    (
        &["0605", "1701Q"],
        "/payment_details/machine_validation",
        "the payment details",
    ),
    (&["1701"], "/machine_validation", "the payment details"),
    (
        &["2550Q"],
        "/local_print_fields/check_",
        "the payment details",
    ),
    (
        &["2550Q"],
        "/local_print_fields/other_payment_",
        "the payment details",
    ),
    (
        &["2550Q"],
        "/local_print_fields/tax_debit_memo_",
        "the payment details",
    ),
    (
        &["2550Q"],
        "/local_print_fields/machine_validation",
        "the payment details",
    ),
    (&["0605"], "/signatures/", "who signed"),
    (&["1702MX"], "/authorized_representative", "who signed"),
    (&["1702MX"], "/president_", "who signed"),
    (&["1702MX"], "/treasurer", "who signed"),
    (
        &["2550Q"],
        "/local_print_fields/non_individual_authorized_officer",
        "who signed",
    ),
    (
        &["2550Q"],
        "/local_print_fields/representative_title",
        "who signed",
    ),
    (
        &["2550Q"],
        "/local_print_fields/taxpayer_or_authorized_representative",
        "who signed",
    ),
    (&["0619E", "0619F"], "/tax_agent_", "the tax agent"),
    (
        &["2550Q"],
        "/local_print_fields/tax_agent_",
        "the tax agent",
    ),
    (
        &["1601C", "2551Q"],
        "/tax_relief_specification",
        "the tax treaty",
    ),
    (&["1701"], "/employers/", "the employers"),
    (&["1701"], "/spouse/", "some details of the spouse"),
    (&["1701"], "/spouse_", "some details of the spouse"),
    (
        &["1701"],
        "/computations/schedule_4_item_17d_description",
        "the text of Schedule 4, item 17D",
    ),
    (
        &["1702MX"],
        "/registered_",
        "the name and address on its later pages",
    ),
    (&["1702RT"], "/registered_address", "the registered address"),
    (
        &["1702MX"],
        "/mandatory_attachment/",
        "some texts of the attachment",
    ),
    (
        &["1702MX"],
        "/schedule_10/descriptions/",
        "the texts of Schedule 10",
    ),
    (&["1702MX"], "/relief_basis/", "the basis of the tax relief"),
    (
        &["1702RT"],
        "/more_rows/",
        "the legal bases of the added rows",
    ),
    (&["1801"], "/family_homes/", "what each family home is"),
    (
        &["1801"],
        "/installment_frequency_other",
        "how often the instalments are paid",
    ),
    (&["2000"], "/schedule1/", "the texts of Schedule 1"),
    (&["2551Q"], "/schedule_1/", "the texts of Schedule 1"),
];

/// What the BIR's file of the form does not hold, in words: on a proved
/// return that is still the other account's word.
pub fn not_in_file(kind: AgentFormKind) -> Vec<&'static str> {
    let mut words = Vec::new();
    for (forms, _, what) in NOT_IN_FILE {
        if forms.contains(&kind.form_code()) && !words.contains(what) {
            words.push(*what);
        }
    }
    words
}

/// The words for the box at `path` of a saved return.
pub fn words_of(kind: AgentFormKind, path: &str) -> Option<&'static str> {
    (NOT_IN_FILE.iter())
        .find(|(forms, start, _)| forms.contains(&kind.form_code()) && path.starts_with(start))
        .map(|(_, _, what)| *what)
}
