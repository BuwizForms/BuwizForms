//! A return as it is kept online, so that every device of an account has it
//! (relay-protocol.md, section 5.6): the form's boxes, what the return says of
//! itself, and what was sent once it is filed. What belongs to one device (its
//! queue, tickets, receipts, how a send stands) never goes along.

use crate::filings::{ReturnName, tin_digits};
pub use bir_submit::KeptState;
use bir_submit::TinKey;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::forms::agent::AgentFormKind;
use crate::forms::queueable::QueueableForm;
use crate::forms::{FilingPeriod, FilingStatus, Form1601CDraft, Form2551QDraft};

/// The row's own: every device has another. The key numbers the returns of a
/// form that is filed as often as needed.
pub(crate) const ROW_FIELDS: [&str; 3] = ["id", "status", NUMBER];

const NUMBER: &str = "open_ended_key";
const NUMBERED: [&str; 6] = ["1606", "1706", "1707", "1707A", "1800", "1801"];

/// What a return says of itself, beside its boxes.
pub(crate) const RECORD_FIELDS: [&str; 10] = [
    "created_at",
    "updated_at",
    "filing_generation",
    "profile_edits",
    "profile_baseline",
    "kept",
    "auto_stops",
    "trigger_date_entered",
    "trigger_parts_typed",
    "trigger_date_model",
];

/// What was sent, once the return is filed.
pub(crate) const FILED_FIELDS: [&str; 4] = [
    "submitted_at",
    "confirmed_at",
    "submission_filename",
    "submitted_payload",
];

/// Names that stay on the device, wherever they stand in a return.
pub(crate) const DEVICE_FIELDS: [&str; 24] = [
    "submitted_dry_run",
    "submitted_via_relay",
    "confirmation_owner_only",
    "confirmation_owner_unknown",
    "relay_receipt",
    "relay_ticket_jti",
    "relay_pending",
    "restored_send_hold",
    "receipt_id",
    "queued_submission_fingerprint",
    "queue_authorization",
    "submission_claim_token",
    "submission_claimed_at",
    "submission_claim_lease_until",
    "submission_put_started_at",
    "submission_attempts",
    "submission_error",
    "last_error",
    "next_retry_at",
    "payment_receipt_path",
    "effective_profile_version_id",
    "profile_snapshot_stale",
    "profile_snapshot_stale_reason",
    "profile_resolution_error",
];

/// A return imported as a row without its boxes.
const PLACEHOLDER: &str = "imported_placeholder";

/// The person's own word that the tax was paid. It proves no payment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaidMark {
    pub paid: bool,
    /// RFC 3339.
    pub changed_at: String,
}

impl PaidMark {
    /// Of two words the later one counts. One without a readable time is the
    /// older.
    pub fn is_later_than(&self, other: &Self) -> bool {
        let at = |mark: &Self| chrono::DateTime::parse_from_rfc3339(&mark.changed_at).ok();
        at(self) > at(other)
    }
}

/// A return ready to be kept online. No `Debug`: it holds the return.
#[derive(Clone, PartialEq)]
pub struct KeptReturn {
    pub state: KeptState,
    /// `record`, `form` and, once filed, `filed`.
    pub content: Value,
}

/// `saved` (a row's `data_json`) as it is kept online. `None` for what is
/// never kept: a form that is not filed at all, an imported row without boxes
/// and a row this version cannot read.
pub fn kept_return(
    kind: AgentFormKind,
    saved: &Value,
    paid: Option<&PaidMark>,
) -> Option<KeptReturn> {
    let saved = saved.as_object()?;
    if never_filed(kind) || saved.get(PLACEHOLDER).is_some_and(|mark| mark == true) {
        return None;
    }
    let status = FilingStatus::deserialize(saved.get("status")?).ok()?;
    let rehearsal = saved
        .get("submitted_dry_run")
        .is_some_and(|dry| dry == true);
    let state = match status {
        FilingStatus::Queued => KeptState::Queued,
        // A rehearsed send reached nobody: elsewhere the return is a draft.
        FilingStatus::Submitted | FilingStatus::Confirmed | FilingStatus::Paid if !rehearsal => {
            KeptState::Filed
        }
        _ => KeptState::Draft,
    };

    let mut parts = [Map::new(), Map::new(), Map::new()];
    for (name, value) in saved {
        let name = name.as_str();
        if ROW_FIELDS.contains(&name) || DEVICE_FIELDS.contains(&name) {
            continue;
        }
        let part = match () {
            () if RECORD_FIELDS.contains(&name) => 0,
            () if FILED_FIELDS.contains(&name) => 1,
            () => 2,
        };
        parts[part].insert(name.to_owned(), without_device_fields(value));
    }
    let [record, mut filed, form] = parts;
    let mut content = Map::new();
    content.insert("record".into(), record.into());
    if state == KeptState::Filed {
        if let Some(paid) = paid {
            filed.insert("paid".into(), serde_json::to_value(paid).ok()?);
        }
        content.insert("filed".into(), filed.into());
    }
    content.insert("form".into(), form.into());
    Some(KeptReturn {
        state,
        content: content.into(),
    })
}

/// The `data_json` of a row with `status` made from a kept return's content;
/// `number` is its key where the form's returns are numbered.
/// Only the names above and the form's boxes are taken, so nothing in it can
/// send the return from here. `None` when this version cannot read it.
pub fn saved_from_kept(
    kind: AgentFormKind,
    content: &Value,
    status: FilingStatus,
    number: u32,
) -> Option<Value> {
    let part = |name: &str| content.get(name).and_then(Value::as_object);
    let filed = matches!(
        status,
        FilingStatus::Submitted | FilingStatus::Confirmed | FilingStatus::Paid
    );
    let sent = match filed {
        true => part("filed")?.clone(),
        false => Map::new(),
    };
    let record = part("record")?;
    let boxes = part("form")?.iter().filter(|(name, _)| {
        let elsewhere = [
            &ROW_FIELDS[..],
            &RECORD_FIELDS,
            &FILED_FIELDS,
            &DEVICE_FIELDS,
        ];
        !elsewhere.iter().any(|names| names.contains(&name.as_str()))
            && name.as_str() != PLACEHOLDER
    });
    let known = |(name, _): &(&String, &Value)| RECORD_FIELDS.contains(&name.as_str());
    let was_sent = |(name, _): &(&String, &Value)| FILED_FIELDS.contains(&name.as_str());
    let mut saved: Map<String, Value> = (boxes.chain(record.iter().filter(known)))
        .chain(sent.iter().filter(was_sent))
        .map(|(name, value)| (name.clone(), without_device_fields(value)))
        .collect();
    saved.insert("id".into(), Value::Null);
    if is_numbered(kind) {
        saved.insert(NUMBER.into(), number.into());
    }
    saved.insert("status".into(), serde_json::to_value(status).ok()?);
    let saved = Value::from(saved);
    readable(kind, &saved).then_some(saved)
}

/// The mark in a kept return's content.
pub fn paid_mark_of(content: &Value) -> Option<PaidMark> {
    PaidMark::deserialize(content.get("filed")?.get("paid")?).ok()
}

fn without_device_fields(value: &Value) -> Value {
    match value {
        Value::Object(fields) => (fields.iter())
            .filter(|(name, _)| !DEVICE_FIELDS.contains(&name.as_str()))
            .map(|(name, value)| (name.clone(), without_device_fields(value)))
            .collect(),
        Value::Array(items) => items.iter().map(without_device_fields).collect(),
        value => value.clone(),
    }
}

/// Where a saved return stands among the rows, and how its file is named.
pub(crate) struct Place {
    pub tin: String,
    pub year: u16,
    pub period: FilingPeriod,
    pub file: String,
}

/// `saved` as its form writes it, and its place.
pub(crate) fn typed(kind: AgentFormKind, saved: &Value) -> Option<(Value, Place)> {
    fn read<F: QueueableForm>(saved: &Value) -> Option<(Value, Place)> {
        let form = F::deserialize(saved).ok()?;
        let place = Place {
            tin: form.tin().to_owned(),
            year: form.taxable_year(),
            period: form.filing_period(),
            file: form.submission_filename(),
        };
        Some((serde_json::to_value(form).ok()?, place))
    }
    match kind {
        AgentFormKind::Form1601C => {
            let form = Form1601CDraft::deserialize(saved).ok()?;
            let place = Place {
                tin: form.tin.clone(),
                year: form.taxable_year,
                period: FilingPeriod::Monthly(form.month),
                file: form.default_submission_filename(),
            };
            Some((serde_json::to_value(form).ok()?, place))
        }
        AgentFormKind::Form2551Q => {
            let form = Form2551QDraft::deserialize(saved).ok()?;
            let place = Place {
                tin: form.tin.clone(),
                year: form.taxable_year,
                period: FilingPeriod::Quarterly(form.quarter),
                file: form.default_submission_filename(),
            };
            Some((serde_json::to_value(form).ok()?, place))
        }
        AgentFormKind::Queueable(kind) => crate::with_queueable_kind!(kind, F => read::<F>(saved)),
    }
}

/// What the server is told of a return beside its content, as its file name
/// has it.
pub struct ReturnPlace {
    /// Fourteen digits.
    pub tin: String,
    /// With its version.
    pub form: String,
    /// Without the clock and the number of an amendment; the year for a return
    /// whose period is not filled in yet.
    pub period: String,
}

/// `None` for a return its form cannot read.
pub fn return_place(kind: AgentFormKind, saved: &Value) -> Option<ReturnPlace> {
    let (_, place) = typed(kind, saved)?;
    let file = crate::transport::iaf_basename(&place.file);
    // A return can be saved before it has an email address.
    let named = format!("{}#a@b#.xml", file.split('#').next()?);
    let form = bir_submit::client::FileName::parse(&named)?.form;
    let fits = |period: &String| {
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"_-".contains(&byte);
        !period.is_empty() && period.len() <= 60 && period.bytes().all(plain)
    };
    let period = ReturnName::of_file(&named).map(|name| name.period);
    Some(ReturnPlace {
        tin: tin_digits(&TinKey::parse(&place.tin)?),
        form,
        period: period
            .filter(fits)
            .unwrap_or_else(|| place.year.to_string()),
    })
}

/// Whether the returns of the form are numbered in the order they were made.
pub(crate) fn is_numbered(kind: AgentFormKind) -> bool {
    NUMBERED.contains(&kind.form_code())
}

pub(crate) fn number_of(saved: &Value) -> Option<u32> {
    saved.get(NUMBER)?.as_u64()?.try_into().ok()
}

/// The fields of `saved` that belong to this device alone.
pub(crate) fn device_part(saved: &Value) -> Map<String, Value> {
    let fields = saved.as_object().into_iter().flatten();
    (fields.filter(|(name, _)| DEVICE_FIELDS.contains(&name.as_str())))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// What two devices compare: the same for the same return, however its fields
/// are ordered.
pub(crate) fn fingerprint(kept: &KeptReturn) -> String {
    fn put(value: &Value, hash: &mut Sha256) {
        match value {
            Value::Object(fields) => {
                let mut sorted: Vec<_> = fields.iter().collect();
                sorted.sort_by_key(|(name, _)| *name);
                hash.update(b"{");
                for (name, value) in sorted {
                    put(&Value::from(name.as_str()), hash);
                    put(value, hash);
                }
                hash.update(b"}");
            }
            Value::Array(items) => {
                hash.update(b"[");
                items.iter().for_each(|item| put(item, hash));
                hash.update(b"]");
            }
            value => hash.update(format!("{value},")),
        }
    }
    let mut hash = Sha256::new();
    hash.update(kept.state.as_str());
    put(&kept.content, &mut hash);
    hex::encode(hash.finalize())
}

/// Whether the two differ at most in what is never a question: when the BIR's
/// confirmation was seen, when the return was begun and last written, and
/// whether its tax was paid.
pub(crate) fn same_return(one: &KeptReturn, other: &KeptReturn) -> bool {
    let plain = |kept: &KeptReturn| {
        let mut kept = kept.clone();
        if let Some(filed) = kept.content.get_mut("filed").and_then(Value::as_object_mut) {
            filed.retain(|name, _| name != "paid" && name != "confirmed_at");
        }
        if let Some(record) = kept
            .content
            .get_mut("record")
            .and_then(Value::as_object_mut)
        {
            record.retain(|name, _| name != "created_at" && name != "updated_at");
        }
        fingerprint(&kept)
    };
    plain(one) == plain(other)
}

/// The codes of the forms whose returns can be kept online, as a share names
/// them.
pub fn filed_forms() -> Vec<&'static str> {
    (AgentFormKind::all().into_iter())
        .filter(|kind| !never_filed(*kind))
        .map(AgentFormKind::form_code)
        .collect()
}

fn never_filed(kind: AgentFormKind) -> bool {
    match kind {
        AgentFormKind::Queueable(kind) => crate::with_queueable_kind!(kind, F => F::NEVER_FILED),
        _ => false,
    }
}

fn readable(kind: AgentFormKind, saved: &Value) -> bool {
    match kind {
        AgentFormKind::Form1601C => Form1601CDraft::deserialize(saved).is_ok(),
        AgentFormKind::Form2551Q => Form2551QDraft::deserialize(saved).is_ok(),
        AgentFormKind::Queueable(kind) => {
            crate::with_queueable_kind!(kind, F => F::deserialize(saved).is_ok())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::forms::queueable::QueueableKind;

    const FORM: AgentFormKind = AgentFormKind::Form2551Q;

    fn saved(status: &str) -> Value {
        let profile: crate::profile::TaxpayerProfile = serde_json::from_value(json!({
            "id": null, "full_name": "Juana Santos", "rdo_code": "040",
            "tin": {"segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000"},
            "line_of_business": "Retail", "registered_address": "1 Example Street, Pasig",
            "zip_code": "1600", "phone": "0280000000", "email": "juana@example.com",
            "default_form_type": "2551Qv2018", "taxpayer_type": "Individual",
            "business_start_date": "2010-01-01",
        }))
        .unwrap();
        let mut saved =
            serde_json::to_value(Form2551QDraft::new_from_profile(&profile, 2026, 1)).unwrap();
        saved["id"] = json!(7);
        saved["status"] = json!(status);
        saved["submitted_at"] = json!("2026-04-20T01:02:03+00:00");
        saved["submitted_payload"] = json!("the file");
        saved["relay_ticket_jti"] = json!("a ticket");
        saved["submission_attempts"] = json!(3);
        saved
    }

    #[test]
    fn a_filed_return_goes_with_what_was_sent_and_without_the_device() {
        let paid = PaidMark {
            paid: true,
            changed_at: "2026-04-21T01:02:03+00:00".into(),
        };
        let kept = kept_return(FORM, &saved("Confirmed"), Some(&paid)).unwrap();
        assert_eq!(kept.state, KeptState::Filed);
        assert_eq!(kept.content["filed"]["submitted_payload"], "the file");
        assert_eq!(paid_mark_of(&kept.content), Some(paid));
        assert_eq!(kept.content["form"]["taxpayer_name"], "Juana Santos");
        let text = kept.content.to_string();
        for name in DEVICE_FIELDS.iter().chain(&ROW_FIELDS) {
            assert!(!text.contains(&format!("\"{name}\":")), "{name}");
        }

        let back = saved_from_kept(FORM, &kept.content, FilingStatus::Confirmed, 1).unwrap();
        let again = kept_return(FORM, &back, paid_mark_of(&kept.content).as_ref()).unwrap();
        assert!(again == kept, "it is the same return on the other device");
    }

    #[test]
    fn a_return_that_reached_nobody_goes_as_a_draft_without_a_filed_part() {
        let mut rehearsed = saved("Submitted");
        rehearsed["submitted_dry_run"] = json!(true);
        for (saved, state) in [
            (saved("Draft"), KeptState::Draft),
            (saved("Queued"), KeptState::Queued),
            (rehearsed, KeptState::Draft),
        ] {
            let kept = kept_return(FORM, &saved, None).unwrap();
            assert_eq!(kept.state, state);
            assert_eq!(kept.content.get("filed"), None);
        }
    }

    #[test]
    fn the_same_return_compares_the_same_and_its_marks_ask_nothing() {
        let kept = |saved: &Value| kept_return(FORM, saved, None).unwrap();
        let one = kept(&saved("Confirmed"));
        let mut turned = one.clone();
        let form = turned.content["form"].as_object().unwrap().clone();
        turned.content["form"] = form.into_iter().rev().collect::<Map<_, _>>().into();
        assert_eq!(fingerprint(&one), fingerprint(&turned));

        let mut later = saved("Confirmed");
        later["confirmed_at"] = json!("2026-04-22T01:02:03+00:00");
        later["updated_at"] = json!("2026-04-22T01:02:03+00:00");
        assert_ne!(fingerprint(&one), fingerprint(&kept(&later)));
        assert!(same_return(&one, &kept(&later)));
        later["taxpayer_name"] = json!("Another name");
        assert!(!same_return(&one, &kept(&later)));
        assert!(!same_return(
            &kept(&saved("Draft")),
            &kept(&saved("Queued"))
        ));
    }

    #[test]
    fn some_rows_are_never_kept() {
        let mut placeholder = saved("Submitted");
        placeholder[PLACEHOLDER] = json!(true);
        assert!(kept_return(FORM, &placeholder, None).is_none());
        assert!(kept_return(FORM, &saved("Something later"), None).is_none());
        let certificate = AgentFormKind::Queueable(QueueableKind::Form2307);
        assert!(kept_return(certificate, &saved("Draft"), None).is_none());
    }

    #[test]
    fn what_another_side_put_beside_the_boxes_is_not_taken() {
        let mut content = kept_return(FORM, &saved("Draft"), None).unwrap().content;
        content["form"]["submission_claim_token"] = json!("send it");
        content["form"]["status"] = json!("Queued");
        content["form"]["submitted_payload"] = json!("another file");
        content["record"]["queue_authorization"] = json!({"form": "2551Q"});
        content["filed"] = json!({"submitted_at": "2026-04-20T01:02:03+00:00"});
        let saved = saved_from_kept(FORM, &content, FilingStatus::Draft, 1).unwrap();
        assert_eq!(saved["status"], "Draft");
        for name in [
            "submission_claim_token",
            "queue_authorization",
            "submitted_payload",
            "submitted_at",
        ] {
            assert_eq!(saved.get(name), None, "{name}");
        }
        content["form"] = json!({"tin": 5});
        assert!(saved_from_kept(FORM, &content, FilingStatus::Draft, 1).is_none());
    }

    #[test]
    fn the_later_word_on_a_payment_counts() {
        let mark = |changed_at: &str| PaidMark {
            paid: true,
            changed_at: changed_at.into(),
        };
        let noon = mark("2026-04-21T12:00:00+08:00");
        assert!(mark("2026-04-21T05:00:00Z").is_later_than(&noon));
        assert!(!mark("2026-04-21T03:00:00Z").is_later_than(&noon));
        assert!(!noon.is_later_than(&noon) && !mark("noon").is_later_than(&noon));
    }

    /// The public fields of each `pub struct` in `source` whose name ends as
    /// one of `ends`.
    fn fields_of(source: &str, ends: &[&str]) -> BTreeMap<String, Vec<String>> {
        let mut found = BTreeMap::new();
        let mut open: Option<(String, Vec<String>)> = None;
        for line in source.lines() {
            if let Some(name) = line
                .strip_prefix("pub struct ")
                .and_then(|rest| rest.strip_suffix(" {"))
                .filter(|name| ends.iter().any(|end| name.ends_with(end)))
            {
                open = Some((name.to_owned(), Vec::new()));
            } else if line == "}" {
                found.extend(open.take());
            } else if let Some((_, fields)) = &mut open
                && let Some((name, _)) = line
                    .strip_prefix("    pub ")
                    .and_then(|rest| rest.split_once(':'))
            {
                fields.push(name.to_owned());
            }
        }
        found
    }

    /// Every field of every saved return is sorted: it stays on the device, it
    /// is the record's or the send's, or `return_boxes.txt` lists it as a box
    /// of its form. A new field stands in none of them until someone decides.
    #[test]
    fn every_field_of_every_return_is_sorted() {
        let sorted = |name: &str| {
            [
                &ROW_FIELDS[..],
                &RECORD_FIELDS,
                &FILED_FIELDS,
                &DEVICE_FIELDS,
            ]
            .iter()
            .any(|names| names.contains(&name))
        };
        let boxes: BTreeMap<&str, Vec<&str>> = include_str!("return_boxes.txt")
            .lines()
            .filter_map(|line| line.split_once(": "))
            .map(|(form, names)| (form, names.split(' ').collect()))
            .collect();
        let forms = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/forms");
        let mut seen = 0;
        let mut unsorted = Vec::new();
        for file in std::fs::read_dir(forms).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|end| end != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for (form, fields) in
                fields_of(&source, &["Draft", "SubmissionLifecycle", "PenaltyState"])
            {
                let known = boxes.get(form.as_str()).cloned().unwrap_or_default();
                seen += usize::from(form.ends_with("Draft") && !known.is_empty());
                unsorted.extend(
                    (fields.iter())
                        // Flattened into the return; read as structs of their own.
                        .filter(|name| !["lifecycle", "penalty"].contains(&name.as_str()))
                        .filter(|name| !sorted(name) && !known.contains(&name.as_str()))
                        .map(|name| format!("{form}.{name}")),
                );
            }
        }
        assert_eq!(
            seen,
            AgentFormKind::all().len(),
            "a form's saved return was not read"
        );
        assert!(
            unsorted.is_empty(),
            "decide for each whether other devices get it: a box of the form goes into \
             return_boxes.txt, what belongs to one device into DEVICE_FIELDS: {unsorted:?}"
        );
    }
}
