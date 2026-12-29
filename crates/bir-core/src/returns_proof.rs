//! Whether a return that another account filed for the owner of its TIN is the
//! one the BIR has. The server proved the file alone; the boxes are the other
//! account's word. So this app works the return out again, writes its file and
//! compares every byte.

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
    eprintln!("DEBUG name {same_name} {name:?} {named:?} file {}", written == file);
    if !same_name || written != file {
        return None;
    }
    worked_out["updated_at"] = saved["updated_at"].clone();
    Some(worked_out)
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

/// What the BIR's file of the form does not hold, in words: on a proved
/// return that is still the other account's word.
pub fn not_in_file(kind: AgentFormKind) -> &'static [&'static str] {
    let _ = kind;
    &[]
}
