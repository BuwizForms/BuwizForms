//! Every sample return as it is kept online and read back on another device.

use bir_core::forms::agent::AgentFormKind;
use bir_core::forms::{FilingStatus, Form1601CDraft, Form2551QDraft};
use bir_core::returns::{KeptState, kept_return, return_place, saved_from_kept};
use serde_json::{Value, json};

/// What the server keeps of one return at most.
const LIMIT: usize = 512 * 1024;

/// `saved` as its form reads it and writes it again.
fn as_its_form_writes_it(kind: AgentFormKind, saved: &Value) -> Value {
    macro_rules! again {
        ($form:ty) => {
            serde_json::to_value(serde_json::from_value::<$form>(saved.clone()).unwrap()).unwrap()
        };
    }
    match kind {
        AgentFormKind::Form1601C => again!(Form1601CDraft),
        AgentFormKind::Form2551Q => again!(Form2551QDraft),
        AgentFormKind::Queueable(kind) => bir_core::with_queueable_kind!(kind, F => again!(F)),
    }
}

/// The samples with every form's own fields as they would stand on a device
/// that sent the return, and the same without what is only that device's.
#[test]
fn every_sample_is_the_same_return_on_another_device() {
    // The largest forms need more than a test thread has.
    let run = std::thread::Builder::new().stack_size(64 << 20).spawn(|| {
        let mut kept_forms = 0;
        for (form, samples) in super::agent_seeds() {
            let kind = AgentFormKind::from_code(form).unwrap();
            if form == "2307" {
                assert!(
                    kept_return(kind, &samples[0], None).is_none(),
                    "never filed"
                );
                continue;
            }
            kept_forms += 1;
            for sample in samples {
                let mut here = sample.clone();
                here["status"] = json!("Confirmed");
                here["submitted_at"] = json!("2026-04-20T01:02:03+00:00");
                here["confirmed_at"] = json!("2026-04-20T02:02:03+00:00");
                here["submission_filename"] = json!("a-file.xml");
                here["submitted_payload"] = json!("the file that was sent");
                let clean = as_its_form_writes_it(kind, &here);
                here["id"] = json!(41);
                here["submission_attempts"] = json!(3);
                here["submission_put_started_at"] = json!("2026-04-20T01:02:00+00:00");
                here["relay_ticket_jti"] = json!("a ticket");
                here["receipt_id"] = json!(12);
                let here = as_its_form_writes_it(kind, &here);

                // Named as the server wants it, with and without an email address.
                let mut unsent = here.clone();
                for (name, value) in unsent.as_object_mut().unwrap() {
                    if name.contains("email") && value.is_string() {
                        *value = json!("");
                    }
                }
                let [place, early] = [&here, &unsent].map(|one| return_place(kind, one).unwrap());
                assert!(place.form.len() <= 20, "{form}");
                assert!(place.form.starts_with(|c: char| c.is_ascii_digit()));
                let plain = place.form.chars().all(|c| c.is_ascii_alphanumeric());
                assert!(plain, "{form}: {}", place.form);
                let family = place.form.split('v').next().unwrap();
                assert_eq!(AgentFormKind::from_code(family), Some(kind), "{form}");
                assert_eq!((place.tin.len(), early.tin == place.tin), (14, true));
                assert_eq!(early.form, place.form, "{form}");
                assert_eq!(early.period, place.period, "{form}");

                let kept = kept_return(kind, &here, None).unwrap();
                assert_eq!(kept.state, KeptState::Filed, "{form}");
                assert!(kept.content.to_string().len() < LIMIT, "{form}");
                let number = sample["open_ended_key"].as_u64().unwrap_or(1) as u32;
                let there = saved_from_kept(kind, &kept.content, FilingStatus::Confirmed, number)
                    .unwrap_or_else(|| panic!("{form}: the other device cannot read it"));
                assert_eq!(
                    there.get("open_ended_key").is_some(),
                    sample.get("open_ended_key").is_some(),
                    "{form}: only a form filed as often as needed has a number"
                );
                let mut there = as_its_form_writes_it(kind, &there);
                let mut clean = clean;
                for saved in [&mut there, &mut clean] {
                    saved["id"] = Value::Null;
                    saved["submission_attempts"] = json!(0);
                }
                assert_eq!(there, clean, "{form}");
            }
        }
        assert_eq!(kept_forms, 43);
    });
    run.unwrap().join().unwrap();
}
