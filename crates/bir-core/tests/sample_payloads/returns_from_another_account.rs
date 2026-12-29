//! Every form's samples as another account would hand them over: the owner's
//! app proves them, on another day too, and notices a changed box.

use bir_core::forms::FilingStatus;
use bir_core::forms::agent::AgentFormKind;
use bir_core::forms::penalty_items::with_clock;
use bir_core::returns::{kept_return, return_place, saved_from_kept};
use bir_core::returns_proof::{file_of, proved};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn on_big_stack(run: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(256 << 20);
    thread.spawn(run).unwrap().join().unwrap();
}

/// As it is in the owner's account. `None` for what is never filed.
fn handed_over(kind: AgentFormKind, seed: &Value) -> Option<Value> {
    let mut sent = seed.clone();
    sent["status"] = json!("Submitted");
    let mut content = kept_return(kind, &sent, None)?.content;
    content["filed"] = json!({});
    let saved = saved_from_kept(kind, &content, FilingStatus::Submitted, 1)?;
    content["filed"]["submitted_payload"] = json!(file_of(kind, &saved)?);
    let place = return_place(kind, &saved)?;
    let name = format!(
        "{}-{}-{}#juana@example.com#.xml",
        place.tin, place.form, place.period
    );
    content["filed"]["submission_filename"] = json!(name);
    saved_from_kept(kind, &content, FilingStatus::Submitted, 1)
}

fn boxes(value: &Value, at: &str, out: &mut Vec<String>) {
    let filed = ["submitted_payload", "submission_filename", "status", "id"];
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                if !filed.contains(&name.as_str()) {
                    let name = name.replace('~', "~0").replace('/', "~1");
                    boxes(value, &format!("{at}/{name}"), out);
                }
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                boxes(value, &format!("{at}/{index}"), out);
            }
        }
        Value::Null => {}
        _ => out.push(at.to_owned()),
    }
}

/// Another value of the same kind, that a box of digits takes too.
fn changed(value: &Value) -> Value {
    match value {
        Value::Bool(on) => json!(!on),
        Value::Number(number) => match number.as_i64() {
            Some(number) => json!(number + 1),
            None => json!(number.as_f64().unwrap() + 1.0),
        },
        Value::String(text) => {
            let mut letters: Vec<char> = text.chars().collect();
            let last = letters.pop();
            letters.push(match last {
                Some('9') => '8',
                Some(digit) if digit.is_ascii_digit() => char::from(digit as u8 + 1),
                Some('X' | 'x') => 'Z',
                Some(_) => 'X',
                None => '7',
            });
            json!(letters.into_iter().collect::<String>())
        }
        _ => unreachable!(),
    }
}

#[test]
fn every_form_is_proved_by_its_file_and_a_changed_box_is_noticed() {
    on_big_stack(|| {
        let later = chrono::Local::now().date_naive() + chrono::Days::new(40);
        let mut forms = 0;
        let mut silent = BTreeSet::new();
        for (slug, seeds) in super::agent_seeds() {
            let kind = AgentFormKind::from_code(slug).unwrap();
            let mut any = false;
            for (index, seed) in seeds.iter().enumerate() {
                let Some(sent) = handed_over(kind, seed) else {
                    continue;
                };
                any = true;
                let Some(ours) = proved(kind, &sent) else {
                    panic!("{slug}, sample {index}: not proved");
                };
                let on_another_day = with_clock(later, || proved(kind, &sent));
                assert!(
                    on_another_day.as_ref() == Some(&ours),
                    "{slug}, sample {index}: another day"
                );

                let mut all = Vec::new();
                boxes(&sent, "", &mut all);
                let mut noticed = 0;
                for at in &all {
                    let mut other = sent.clone();
                    let value = other.pointer_mut(at).unwrap();
                    *value = changed(value);
                    match proved(kind, &other) {
                        None => noticed += 1,
                        // Worked out again: what was sent along does not count.
                        Some(other) if other == ours => {}
                        Some(_) => {
                            let any_row = at.split('/').map(|part| {
                                let row = !part.is_empty()
                                    && part.bytes().all(|byte| byte.is_ascii_digit());
                                if row { "#" } else { part }
                            });
                            silent.insert(format!(
                                "{slug} {}",
                                any_row.collect::<Vec<_>>().join("/")
                            ));
                        }
                    }
                }
                assert!(noticed > 0, "{slug}, sample {index}: no box is noticed");
            }
            forms += usize::from(any);
        }
        assert_eq!(forms, 43, "every form that is filed");
        for line in &silent {
            println!("SILENT {line}");
        }
    });
}
