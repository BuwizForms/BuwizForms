//! What single items of a return show on the paper, and the smallest type its
//! texts print in.

use super::*;
use crate::print_slug_for;

/// 2551Q's item 12A prints the words of the chosen relief, never its number,
/// and a long name of item 17's credit goes on under its first line.
#[test]
fn a_2551q_prints_the_relief_in_words_and_the_whole_name_of_a_credit() {
    setup();
    let opened = open("2551Q", 3);
    let mut draft: bir_core::forms::form_2551q::Form2551QDraft =
        serde_json::from_value(opened["draft"].clone()).unwrap();
    draft.tax_relief = true;
    for (choice, words) in [("1", "SPECIAL RATE"), ("2", "INTERNATIONAL TAX TREATY")] {
        draft.tax_relief_specification = choice.into();
        let paper = sheet_joins::paper("2551q-2018", &draft.to_print_field_map());
        let shown = sheet_joins::on_paper(&paper, "p1c42").replace('\n', " ");
        assert_eq!(shown.trim(), words, "choice {choice}");
    }
    let name = "WORDONE WORDTWO WORDTHREE WORDFOUR WORDFIVE WORDSIX";
    draft.other_tax_credit = 500.0;
    draft.other_tax_credit_description = name.into();
    let paper = sheet_joins::paper("2551q-2018", &draft.to_print_field_map());
    let shown = sheet_joins::on_paper(&paper, "p1c187").replace('\n', " ");
    assert_eq!(shown.trim(), name);
}

/// The dates a 1600WP attests print a digit a box: from and to, month, day
/// and year.
#[test]
fn the_dates_a_1600wp_attests_print_a_digit_a_box() {
    setup();
    let opened = open("1600WP", 6);
    let mut draft: bir_core::forms::form_1600wp::Form1600WpDraft =
        serde_json::from_value(opened["draft"].clone()).unwrap();
    draft.day = 15;
    let kind = AgentFormKind::from_code("1600WP").unwrap();
    let (fields, _, _) =
        with_database(|db| print_map(db, kind, &serde_json::to_value(&draft).unwrap())).unwrap();
    let paper = sheet_joins::paper(print_slug_for("1600WP").unwrap(), &fields);
    let year = draft.year.to_string();
    for (cell, digits) in [
        ("p1c62", "06"),
        ("p1c63", "15"),
        ("p1c64", year.as_str()),
        ("p1c65", "06"),
        ("p1c66", "15"),
        ("p1c67", year.as_str()),
    ] {
        assert_eq!(sheet_joins::on_paper(&paper, cell), digits, "{cell}");
    }
}

/// The least a text prints in, in points on the A4 paper (a tick and a letter
/// in a box of its own are drawn to fit the box).
const LEAST_TEXT_PT: f64 = 6.2;

/// On every form the texts of the sample returns print at [`LEAST_TEXT_PT`]
/// or more.
#[test]
fn the_texts_of_every_form_print_in_a_type_that_can_be_read() {
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/v2-print-input");
    let (mut small, mut read, mut forms) = (Vec::new(), 0, BTreeSet::new());
    for entry in std::fs::read_dir(samples).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let sample: Value = serde_json::from_str(&text).unwrap();
        let (stem, slug) = (
            sample["stem"].as_str().unwrap(),
            sample["slug"].as_str().unwrap(),
        );
        forms.insert(slug.to_owned());
        let fields: BTreeMap<String, String> =
            serde_json::from_value(sample["print_map_fields"].clone()).unwrap();
        let paper = sheet_joins::paper(slug, &fields);
        for page in paper.papers.iter().flat_map(|paper| &paper.pages) {
            let scale = bir_sheet::fit_scale(page.width, page.height).unwrap();
            for cell in &page.cells {
                for run in &cell.runs {
                    let text = run.text.text.trim();
                    let words = text.chars().count() > 1;
                    if words && text.chars().any(char::is_alphabetic) {
                        read += 1;
                        let size = run.text.size * scale;
                        if size < LEAST_TEXT_PT - 0.005 {
                            small.push(format!("{stem} {} {text:?} {size:.2} pt", cell.cell.id));
                        }
                    }
                }
            }
        }
    }
    assert_eq!(forms.len(), 44);
    assert!(read > 500, "{read} texts");
    assert!(small.is_empty(), "{small:#?}");
}
