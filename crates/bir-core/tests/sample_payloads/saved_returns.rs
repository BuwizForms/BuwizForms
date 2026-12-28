//! Returns saved by an earlier build open, check and file the same.
//!
//! `fixtures/saved-returns/` holds the exact texts: the JSON the database keeps
//! of a return, and a 2550Q file as it is imported. They stand for what is on
//! people's machines, so they are never written again from newer code. A test
//! that fails here means a saved return would change or stop opening.

use bir_core::db::Database;
use bir_core::filing_queue::QueueAuthSource;
use bir_core::forms::form_1601fq::Form1601FqDraft;
use bir_core::forms::form_2550q::Form2550QDraft;
use bir_core::forms::queueable::QueueableForm;
use serde_json::{Value, json};

const Q2550_ROWS: &str = include_str!("fixtures/saved-returns/2550q-with-rows.json");
const Q2550_IMPORTED: &str = include_str!("fixtures/saved-returns/2550q-imported.json");
const Q2550_FILE: &str = include_str!("fixtures/saved-returns/2550q-import.xml");
const FQ1601: &str = include_str!("fixtures/saved-returns/1601fq.json");

fn official(stem: &str) -> String {
    std::fs::read_to_string(crate::samples_dir().join(format!("{stem}.official.xml")))
        .expect("the official upload of the sample")
}

/// The saved text opens, and saving it again writes the same text, both alone
/// and through the database.
fn opens_and_saves_the_same<F: QueueableForm>(saved: &str) -> F {
    let draft: F = serde_json::from_str(saved).expect("a saved return opens");
    assert_eq!(serde_json::to_string(&draft).unwrap(), saved);

    bir_core::test_env::with_var("EBIR_TEST_ENV", Some("1"), || {
        let file = tempfile::NamedTempFile::new().unwrap();
        let db = Database::open(file.path()).expect("a scratch database");
        db.save_queueable_draft(&draft).expect("saves");
        let mut read: F = db
            .get_queueable_draft(draft.tin(), draft.taxable_year(), draft.period_column())
            .expect("reads")
            .expect("the return is there");
        read.set_draft_id(draft.draft_id());
        assert_eq!(serde_json::to_string(&read).unwrap(), saved);
    });
    draft
}

fn changed(saved: &str, change: impl FnOnce(&mut Value)) -> Result<Form2550QDraft, String> {
    let mut value: Value = serde_json::from_str(saved).unwrap();
    change(&mut value);
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// What the check says about the texts kept beside the typed values. The same
/// answer keeps the return out of the queue.
fn refusal(draft: Form2550QDraft, field: &str) -> String {
    let errors = draft.validate();
    let message = errors
        .iter()
        .find(|(name, _)| name == field)
        .unwrap_or_else(|| panic!("{field} is not refused: {errors:?}"))
        .1
        .clone();
    let queued = draft
        .clone()
        .queue(QueueAuthSource::Gui)
        .expect_err("a refused return is not queued");
    assert!(
        queued.contains(&(field.to_string(), message.clone())),
        "{queued:?}"
    );
    message
}

#[test]
fn a_saved_2550q_with_rows_opens_checks_and_files_the_same() {
    let mut draft: Form2550QDraft = opens_and_saves_the_same(Q2550_ROWS);
    assert_eq!(draft.validate(), Vec::new());
    assert_eq!(
        draft.official_payload().expect("files"),
        official("2550Q-122025Q1-schedules")
    );
    assert_eq!(
        draft.ensure_repeating_row_ids(),
        Ok(false),
        "every row keeps the name it was saved with"
    );
    draft.queue(QueueAuthSource::Gui).expect("queues");
}

#[test]
fn a_saved_2550q_that_was_imported_opens_and_checks_the_same() {
    let mut draft: Form2550QDraft = opens_and_saves_the_same(Q2550_IMPORTED);
    assert_eq!(draft.validate(), Vec::new());
    draft.queue(QueueAuthSource::Gui).expect("queues");
}

#[test]
fn an_imported_2550q_file_gives_the_same_return() {
    let draft = Form2550QDraft::from_bir_xml_payload(Q2550_FILE).expect("the file imports");
    // An import is stamped with the time it is made; all else is fixed.
    let mut imported = serde_json::to_value(&draft).unwrap();
    let expected: Value = serde_json::from_str(Q2550_IMPORTED).unwrap();
    for stamp in ["created_at", "updated_at"] {
        assert!(imported[stamp].is_string());
        imported[stamp] = expected[stamp].clone();
    }
    assert_eq!(imported, expected);
    assert_eq!(
        draft.try_to_bir_xml_payload().expect("writes the file"),
        Q2550_FILE
    );
}

#[test]
fn a_2550q_whose_kept_texts_do_not_fit_is_refused_in_the_same_words() {
    let raw = "raw_editor_state";
    let bindings = "raw_editor_state.bindings";
    let first = "row-00000000000000000001";

    let draft = changed(Q2550_IMPORTED, |value| {
        value[raw]["singleton_fields"]["frm2550qv2024:nothing"] =
            json!({"state": "text", "text": "1"});
    });
    assert_eq!(
        refusal(draft.unwrap(), bindings),
        "Raw editor bindings are invalid: 2550Q raw editor state contains unbound singleton \
         field frm2550qv2024:nothing"
    );

    let draft = changed(Q2550_IMPORTED, |value| {
        value["schedule_1"].as_array_mut().unwrap().pop();
    });
    assert_eq!(
        refusal(draft.unwrap(), bindings),
        "Raw editor bindings are invalid: 2550Q raw editor state contains orphan Schedule 1 row \
         row-00000000000000000002"
    );

    let draft = changed(Q2550_IMPORTED, |value| {
        value["schedule_1"][0]["instance_id"] = Value::Null;
    });
    assert_eq!(
        refusal(draft.unwrap(), bindings),
        "Raw editor bindings are invalid: 2550Q Schedule 1 has persisted raw repeated values \
         while at least one row lacks stable identity"
    );

    let draft = changed(Q2550_IMPORTED, |value| {
        value["schedule_1"][1]["instance_id"] = json!(first);
    });
    assert_eq!(
        refusal(draft.unwrap(), "repeated_row_identity"),
        "Repeated-row identity is invalid: Schedule 1 contains duplicate stable row ID \
         row-00000000000000000001"
    );

    let draft = changed(Q2550_IMPORTED, |value| {
        value[raw]["repeated_fields"]["schedule-1"][first]["txtDescription1"]["text"] =
            json!("ANOTHER BUILDING");
    });
    assert_eq!(
        refusal(
            draft.unwrap(),
            "raw_editor.schedule-1/row-00000000000000000001/txtDescription1"
        ),
        "Captured raw editor text disagrees with the typed draft value; checked XML refuses the \
         typed projection and leaves the raw text unchanged"
    );
}

#[test]
fn a_2550q_with_an_unknown_row_name_or_text_shape_does_not_open() {
    let bad_name = changed(Q2550_IMPORTED, |value| {
        value["schedule_1"][0]["instance_id"] = json!("row 1");
    });
    assert_eq!(
        bad_name.unwrap_err(),
        "stable instance ID contains invalid character ' ' at byte 3"
    );
    let bad_shape = changed(Q2550_IMPORTED, |value| {
        value["raw_editor_state"]["singleton_fields"]["frm2550qv2024:txtRDOCode"]["extra"] =
            json!(1);
    });
    assert!(bad_shape.is_err());

    // The two shapes a kept text has.
    let absent = changed(Q2550_IMPORTED, |value| {
        value["raw_editor_state"]["singleton_fields"]["frm2550qv2024:txtRDOCode"] =
            json!({"state": "absent"});
    });
    let written = serde_json::to_value(absent.unwrap()).unwrap();
    assert_eq!(
        written["raw_editor_state"]["singleton_fields"]["frm2550qv2024:txtRDOCode"],
        json!({"state": "absent"})
    );
}

#[test]
fn a_saved_1601fq_opens_checks_and_files_the_same() {
    let mut draft: Form1601FqDraft = opens_and_saves_the_same(FQ1601);
    assert_eq!(QueueableForm::validate(&draft), Vec::new());
    assert_eq!(
        draft.to_bir_xml_payload().expect("files"),
        official("1601FQ-2025Q2")
    );
    draft.ensure_schedule1_row_ids();
    assert_eq!(
        serde_json::to_string(&draft).unwrap(),
        FQ1601,
        "every row keeps the name it was saved with"
    );
    draft.queue(QueueAuthSource::Gui).expect("queues");
}

#[test]
fn a_1601fq_saved_without_row_names_gets_them_in_order() {
    let mut value: Value = serde_json::from_str(FQ1601).unwrap();
    for row in value["schedule1"].as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("instance_id");
    }
    value
        .as_object_mut()
        .unwrap()
        .remove("schedule1_next_row_ordinal");
    let mut draft: Form1601FqDraft = serde_json::from_value(value).expect("opens");
    draft.ensure_schedule1_row_ids();
    assert_eq!(serde_json::to_string(&draft).unwrap(), FQ1601);
}
