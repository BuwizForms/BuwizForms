//! A press on a box of the preview opens the field the box prints: each cell
//! carries the key its join gives it, and that key is a field of the form's
//! page.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use bir_sheet::{SheetData, embedded_sheet, embedded_slugs};
use serde_json::Value;

/// Every cell or box a sheet joins, with the key it prints. A derived join's
/// value is made of several fields, so its cell names none.
fn joined(sheet: &SheetData) -> Vec<(String, String)> {
    let cells = &sheet.writer_cells;
    let mut out = Vec::new();
    let mut put = |id: &String, key: &String| out.push((id.clone(), key.clone()));
    for join in &cells.joins {
        join.html_ids
            .iter()
            .for_each(|id| put(id, &join.writer_key));
    }
    for join in &cells.peso_joins {
        join.html_ids
            .iter()
            .for_each(|id| put(id, &join.writer_key));
    }
    for join in &cells.xbox_joins {
        join.html_ids
            .iter()
            .for_each(|id| put(id, &join.writer_key));
    }
    for join in &cells.money_joins {
        for part in &join.cells {
            put(&part.peso_html_id, &join.writer_key);
            for id in [&part.cent_html_id, &part.decimal_html_id]
                .into_iter()
                .flatten()
            {
                put(id, &join.writer_key);
            }
        }
    }
    for join in &cells.date_joins {
        put(&join.mm_html_id, &join.writer_key);
        put(&join.yyyy_html_id, &join.writer_key);
        join.dd_html_id
            .iter()
            .for_each(|id| put(id, &join.writer_key));
    }
    out
}

/// The keys of the fields on each form's page, by its sheet.
fn page_keys() -> BTreeMap<String, BTreeSet<String>> {
    let forms = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forms");
    let read = |name: &str| -> Value {
        let text = std::fs::read_to_string(forms.join(name)).expect("a file of forms/");
        serde_json::from_str(&text).expect("JSON")
    };
    let (mut schema, overrides) = (read("forms-schema.json"), read("schema-overrides.json"));
    // The page of the 1700 is that of its 2018 revision, in a file of its own.
    let page_1700 = read("screen-1700-v2018.json");
    for form in schema.as_array_mut().expect("the forms") {
        if form["s"] == page_1700["s"] {
            *form = page_1700.clone();
        }
    }
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let key_of = |field: &Value| field["k"].as_str().map(str::to_string);
    let mut out = BTreeMap::new();
    for form in list(&schema) {
        let Some(slug) = form["s"].as_str() else {
            continue;
        };
        let mut keys = BTreeSet::new();
        for item in list(&form["parts"])
            .iter()
            .flat_map(|part| list(&part["items"]))
        {
            keys.extend(list(&item["f"]).iter().filter_map(key_of));
            if item.get("rows").is_some() {
                let cells = list(&item["keys"]).into_iter().flat_map(|row| list(&row));
                keys.extend(cells.filter_map(|cell| cell.as_str().map(str::to_string)));
            }
        }
        let added = form["c"]
            .as_str()
            .and_then(|code| overrides[code].as_object());
        for (_, part) in added
            .into_iter()
            .flatten()
            .filter(|(k, _)| k.starts_with("add:"))
        {
            keys.extend(list(&part["fields"]).iter().filter_map(key_of));
        }
        out.insert(slug.to_string(), keys);
    }
    out
}

/// Printed keys the page has no field of its own for: rows added in a pop-up,
/// the second line of an address, a value the page keeps under another name.
fn has_no_field_of_its_own(slug: &str, key: &str) -> bool {
    match slug {
        "1801-2018" => key.starts_with("frm1801v2018:sched"),
        "2200s-2018" => key.starts_with("frm2200S:txtsched1"),
        // The rows of its schedules, filled in a pop-up: `txtAmt3A2`. The
        // fields of the page itself are `frm2550m:…`.
        "2550m-2007" => !key.contains(':') && key.ends_with(|last: char| last.is_ascii_digit()),
        "1701q-2018" => key == "frm1701q:txtAddress2",
        "1702q-2018" => key == "frm1702q:txtTelNum",
        // The page lists five items in Schedules A and B and adds the sixth to
        // the tenth, which print in the form's rows.
        "1800-2018" => {
            (key.starts_with("frm1800v2018:sched") && key.ends_with(['5', '6', '7', '8', '9']))
                || ["frm1800v2018:txtRegAddress2", "frm1800v2018:txtResAddress2"].contains(&key)
        }
        "2000-dst-2018" => key == "frm2000:txtAddress2",
        "2000-ot-2018" => key == "frm2000OT:txtAddress2",
        "2551q-2018" => ["txtEmail", "frm2551Qv2018:txtPg2TaxpayerName"].contains(&key),
        _ => false,
    }
}

#[test]
fn every_joined_cell_names_a_field_of_its_forms_page() {
    let pages = page_keys();
    let mut faults = Vec::new();
    let mut checked = 0usize;
    for slug in embedded_slugs() {
        let sheet = embedded_sheet(slug).expect("a committed sheet");
        let cells: BTreeMap<&str, &str> = (sheet.papers.iter())
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .map(|cell| (cell.id.as_str(), cell.writer_key.as_str()))
            .collect();
        for (id, key) in joined(&sheet) {
            checked += 1;
            // One box of a cell with several (`p1c13-i1`) has its own key.
            let (cell, own_box) = match id.split_once('-') {
                Some((cell, _)) => (cell, true),
                None => (id.as_str(), false),
            };
            match cells.get(cell) {
                None => faults.push(format!("{slug} has no cell {id} ({key})")),
                Some(named) if !own_box && *named != key => {
                    faults.push(format!("{slug} {id} names {named}, its join {key}"));
                }
                Some(_) => {}
            }
            let on_page = || pages.get(slug).is_some_and(|keys| keys.contains(&key));
            if !key.starts_with("derived:") && !has_no_field_of_its_own(slug, &key) && !on_page() {
                faults.push(format!("{slug} {id}: {key} is no field of the page"));
            }
        }
    }
    assert!(checked > 7_000, "{checked} joined cells");
    assert!(faults.is_empty(), "{}: {faults:#?}", faults.len());
}

/// The peso and the centavo box of an amount open the same field.
#[test]
fn both_boxes_of_an_amount_name_its_field() {
    for (slug, boxes, key) in [
        ("2551q-2018", ["p1c55", "p1c57"], "frm2551Qv2018:txt15"),
        ("1606-2018", ["p2c131", "p2c133"], "frm1606:txtTax"),
        ("1706-2018", ["p2c152", "p2c154"], "frm1706:txtTax"),
    ] {
        let sheet = embedded_sheet(slug).expect("a committed sheet");
        for id in boxes {
            let mut cells =
                (sheet.papers.iter().flat_map(|paper| &paper.pages)).flat_map(|page| &page.cells);
            let cell = cells
                .find(|cell| cell.id == id)
                .expect("a cell of the sheet");
            assert_eq!(cell.writer_key, key, "{slug} {id}");
        }
    }
}
