//! What the committed sheets hold: their boxes, joins, bands and captions. A
//! sheet (`sheets/<form>.json`) is the form's layout and is corrected there by
//! hand; `docs/FORMS.md` says how.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use bir_sheet::SheetData;
use sha2::{Digest, Sha256};

fn sheet(slug: &str) -> SheetData {
    bir_sheet::embedded_sheet(slug).unwrap_or_else(|error| panic!("{slug}: {error}"))
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn rows_that_grow_are_listed_on_their_pages() {
    let mut forms = Vec::new();
    let (mut page_count, mut field_count) = (0usize, 0usize);
    for slug in bir_sheet::embedded_slugs() {
        let data = sheet(slug);
        let pages = data.papers.iter().flat_map(|paper| &paper.pages);
        let layouts: Vec<_> = (pages.enumerate())
            .filter_map(|(index, page)| Some((index + 1, page.rule6_layout.as_ref()?)))
            .collect();
        for (number, layout) in &layouts {
            assert_eq!(layout.page as usize, *number, "{slug}");
            assert!(!layout.rule6_fields.is_empty(), "{slug}: page {number}");
            field_count += layout.rule6_fields.len();
        }
        page_count += layouts.len();
        if !layouts.is_empty() {
            forms.push(slug);
        }
    }
    assert_eq!(
        forms,
        [
            "1601c-2018",
            "1603q-2018",
            "1606-2018",
            "1700-2018",
            "1701-2018",
            "1701a-2018",
            "1701ms-2024",
            "1701q-2018",
            "1702mx-2018c",
            "1706-2018",
            "2000-ot-2018",
            "2550q-2024",
            "2551q-2018",
        ]
    );
    assert_eq!((page_count, field_count), (16, 31));
}

#[test]
fn money_join_targets_carry_writer_key_metadata() {
    let mut targets = 0usize;
    for slug in bir_sheet::embedded_slugs() {
        let data = sheet(slug);
        let cells: BTreeMap<_, _> = data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .map(|cell| (cell.id.as_str(), cell))
            .collect();
        for join in &data.writer_cells.money_joins {
            for money_cells in &join.cells {
                for id in [
                    Some(money_cells.peso_html_id.as_str()),
                    money_cells.cent_html_id.as_deref(),
                    money_cells.decimal_html_id.as_deref(),
                ]
                .into_iter()
                .flatten()
                {
                    targets += 1;
                    assert_eq!(
                        cells.get(id).map(|cell| cell.writer_key.as_str()),
                        Some(join.writer_key.as_str()),
                        "{slug}: money target {id} lost its writer key"
                    );
                }
            }
        }
    }
    assert_eq!(targets, 1144, "money join target inventory");
}

#[test]
fn whole_peso_date_and_xbox_targets_carry_writer_key_metadata() {
    let data = sheet("1701-2018");
    let cells: BTreeMap<_, _> = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    for (html_id, writer_key) in [
        ("p1c87", "frm1701:txtPg1I22ATaxDue"),
        ("p1c45", "frm1701:txtPg1I10BirthDate"),
        ("p1c46", "frm1701:txtPg1I10BirthDate"),
        ("p1c47", "frm1701:txtPg1I10BirthDate"),
        ("p1c7", "frm1701:rdoPg1I2AmendedYes"),
    ] {
        assert_eq!(
            cells.get(html_id).map(|cell| cell.writer_key.as_str()),
            Some(writer_key),
            "1701-2018 target {html_id} lost its writer key"
        );
    }
}

#[test]
fn empty_joined_schedule_total_cells_carry_promoted_inputs() {
    let data = sheet("1600wp-2010");
    let cells: BTreeMap<_, _> = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    for html_id in ["p1c241", "p1c243"] {
        let cell = cells
            .get(html_id)
            .unwrap_or_else(|| panic!("missing {html_id}"));
        assert_eq!(
            cell.inputs.len(),
            1,
            "{html_id} must carry one promoted input"
        );
        let input = &cell.inputs[0];
        assert_eq!(input.id, format!("{html_id}-i"));
        assert_eq!(input.name, html_id);
        // Amount value-padding normalization widens the print filler injected
        // input's raw 1.92 pt right inset by two trailing slots.
        assert_eq!(input.inset, [0.96, 3.92, 0.96, 2.0]);
    }
}

#[test]
fn donor_estate_derived_joins_remove_superseded_exclusions() {
    for (slug, writer_keys, html_ids) in [
        (
            "1800-2018",
            vec!["frm1800v2018:txtZipCode", "frm1800v2018:TaxTreaty"],
            vec!["p1c26", "p1c57"],
        ),
        (
            "1801-2018",
            vec![
                "frm1801v2018:txtDateMonth",
                "frm1801v2018:txtDateDay",
                "frm1801v2018:txtDateYear",
                "frm1801v2018:txtTINE1",
                "frm1801v2018:txtTINE2",
                "frm1801v2018:txtTINE3",
                "frm1801v2018:txtBranchCodeE",
                "frm1801v2018:telephoneNumber",
                "frm1801v2018:treatyY",
                "frm1801v2018:freq_Mon",
                "frm1801v2018:freq_Qtr",
                "frm1801v2018:freq_Semi",
                "frm1801v2018:freq_Other",
                "frm1801v2018:freqOtherInput",
                "frm1801v2018:txtInstallmentYear",
            ],
            vec![
                "p1c4", "p1c31", "p1c32", "p1c33", "p1c38", "p1c50", "p1c51", "p1c52", "p1c53",
                "p1c197", "p1c201",
            ],
        ),
    ] {
        let data = sheet(slug);
        for writer_key in writer_keys {
            assert!(
                !data
                    .writer_cells
                    .not_joined
                    .iter()
                    .any(|row| row.writer_keys.iter().any(|key| key == writer_key)),
                "{slug}: superseded writer key {writer_key} remains not_joined"
            );
        }
        for html_id in html_ids {
            assert!(
                !data
                    .writer_cells
                    .not_joined_cells
                    .iter()
                    .any(|row| row.html_id == html_id),
                "{slug}: derived target {html_id} remains not_joined_cells"
            );
        }
    }
}

/// Every place a value prints in is a box to press: the cell a join names, or
/// the one that holds the input it names, is fillable and carries its key. No
/// such box is also listed with a reason to stay blank.
#[test]
fn every_join_target_is_a_box_with_its_key() {
    let mut targets = 0usize;
    let mut wrong = Vec::new();
    for slug in bir_sheet::embedded_slugs() {
        let data = sheet(slug);
        let mut cells = BTreeMap::new();
        for cell in data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
        {
            cells.insert(cell.id.as_str(), cell);
            cells.extend(cell.inputs.iter().map(|input| (input.id.as_str(), cell)));
        }
        let mut check = |kind: &str, id: &str, key: &str| {
            targets += 1;
            let boxed = |cell: &&bir_sheet::CellData| cell.fillable() && cell.writer_key == key;
            if !cells.get(id).is_some_and(boxed) {
                wrong.push(format!("{slug}: {id} is no box of the {kind} {key}"));
            }
        };
        let joins = &data.writer_cells;
        for join in &joins.joins {
            for id in &join.html_ids {
                check("text", id, &join.writer_key);
            }
        }
        for join in &joins.money_joins {
            for money_cells in &join.cells {
                for id in [
                    Some(money_cells.peso_html_id.as_str()),
                    money_cells.cent_html_id.as_deref(),
                    money_cells.decimal_html_id.as_deref(),
                ]
                .into_iter()
                .flatten()
                {
                    check("money", id, &join.writer_key);
                }
            }
        }
        for join in &joins.peso_joins {
            for id in &join.html_ids {
                check("peso", id, &join.writer_key);
            }
        }
        for join in &joins.date_joins {
            for id in [
                Some(join.mm_html_id.as_str()),
                join.dd_html_id.as_deref(),
                Some(join.yyyy_html_id.as_str()),
            ]
            .into_iter()
            .flatten()
            {
                check("date", id, &join.writer_key);
            }
        }
        for join in &joins.xbox_joins {
            for id in &join.html_ids {
                check("tick", id, &join.writer_key);
            }
        }
        for join in &joins.derived_joins {
            check("derived value", &join.html_id, &join.writer_key);
        }
        for row in &joins.not_joined_cells {
            let cell = cells.get(row.html_id.as_str());
            if let Some(cell) = cell.filter(|cell| !cell.writer_key.is_empty()) {
                let id = &cell.id;
                wrong.push(format!("{slug}: {id} has a key and a reason to stay blank"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(targets, 7135, "places the forms print a value in");
}

#[test]
fn form_2307_signature_lines_match_the_v2_print_positions() {
    let data = sheet("2307-2018");
    let page = &data.papers[0].pages[0];
    for (cell_id, oracle_x) in [
        ("p1c127", 46.826690673828125),
        ("p1c193", 46.82973861694336),
    ] {
        let cell = page
            .cells
            .iter()
            .find(|cell| cell.id == cell_id)
            .expect("signature cell");
        let input = cell.inputs.first().expect("signature input");
        assert_eq!(
            input.style.align,
            bir_sheet::TextAlign::Left,
            "{cell_id} follows the print path's left layout"
        );
        let print_x = (cell.x + input.inset[3]) * page.transform[0] + page.transform[4];
        assert!(
            (print_x - oracle_x).abs() <= 0.5,
            "{cell_id}: left edge {print_x} differs from {oracle_x} by {}",
            (print_x - oracle_x).abs()
        );
    }
}

#[test]
fn font_fallback_is_committed_for_every_bullet_caption() {
    let mut bullet_forms = BTreeSet::new();
    let mut fallback_forms = BTreeSet::new();
    let mut bullets = 0usize;
    let mut fallback = 0usize;
    for slug in bir_sheet::embedded_slugs() {
        let data = sheet(slug);
        for caption in data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.captions)
        {
            if caption.font_fallback {
                fallback += 1;
                fallback_forms.insert(slug);
            }
            if caption.text.contains('●') {
                bullets += 1;
                bullet_forms.insert(slug);
                assert!(
                    caption.font_fallback,
                    "{slug}: caption {} needs the U+25CF fallback but does not say so",
                    caption.id
                );
                assert!(
                    caption.size > 0.0 && caption.colour != "#00000000" && caption.colour != "none",
                    "{slug}: caption {} has no visible ink geometry",
                    caption.id
                );
            }
        }
    }
    assert_eq!(bullets, 471, "U+25CF caption inventory");
    assert_eq!(bullet_forms.len(), 23, "forms using U+25CF captions");
    assert_eq!(fallback, 550, "font-fallback caption inventory");
    assert_eq!(fallback_forms.len(), 26, "forms using font fallback");
}

#[test]
fn writer_right_aligned_amounts_carry_print_value_padding() {
    let data = sheet("1600-pt-2018");
    let cells: BTreeMap<_, _> = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let amount = cells["p2c19"].inputs.first().expect("amount input");
    assert_eq!(amount.inset[1], 2.48, "right value inset includes 2 pt");
    let rate = cells["p2c20"].inputs.first().expect("rate input");
    assert_eq!(rate.inset[1], 0.48, "centred rates are not right padded");

    let decimal_data = sheet("0605-1999");
    let decimal_cells: BTreeMap<_, _> = decimal_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let decimal = decimal_cells["p1c56"]
        .inputs
        .first()
        .expect("decimal input");
    assert_eq!(
        decimal.inset[1], 1.75,
        "preprinted-decimal peso values use 1 pt"
    );

    let text_data = sheet("2307-2018");
    let text_cells: BTreeMap<_, _> = text_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let description = text_cells["p1c34"]
        .inputs
        .first()
        .expect("description input");
    assert_eq!(
        description.inset[1], 0.96,
        "description text is not numeric padding"
    );
    let month_amount = text_cells["p1c195"]
        .inputs
        .first()
        .expect("month amount input");
    assert_eq!(
        month_amount.inset[1], 2.96,
        "month amount columns are numeric"
    );

    let quarterly_data = sheet("2550q-2024");
    let quarterly_cells: BTreeMap<_, _> = quarterly_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let income_payment = quarterly_cells["p2c219"]
        .inputs
        .first()
        .expect("income-payment amount input");
    assert_eq!(
        income_payment.inset[1], 2.5,
        "txtIncomePayment is numeric despite the txt/In boundary"
    );

    let quarterly_data = sheet("1601-fq-2020");
    let quarterly_cells: BTreeMap<_, _> = quarterly_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let nature = quarterly_cells["p2c19"]
        .inputs
        .first()
        .expect("nature input");
    assert_eq!(
        nature.inset[1], 0.48,
        "nature-of-payment text is not numeric"
    );
    let amount = quarterly_cells["p2c20"]
        .inputs
        .first()
        .expect("amount input");
    assert_eq!(amount.inset[1], 2.48, "the paired amount column is numeric");
}

#[test]
fn repeated_money_targets_keep_the_first_and_repeat_boxes() {
    for (slug, writer_key, first, repeat) in [
        (
            "1606-2018",
            "frm1606:txtTax",
            ("p1c70", "p1c72"),
            ("p2c131", "p2c133"),
        ),
        (
            "1706-2018",
            "frm1706:txtTax",
            ("p1c84", "p1c86"),
            ("p2c152", "p2c154"),
        ),
    ] {
        let data = sheet(slug);
        let join = data
            .writer_cells
            .money_joins
            .iter()
            .find(|join| join.writer_key == writer_key)
            .expect("repeated money join");
        let pairs: Vec<(&str, &str)> = join
            .cells
            .iter()
            .filter_map(|cell| {
                cell.cent_html_id
                    .as_deref()
                    .map(|cent| (cell.peso_html_id.as_str(), cent))
            })
            .collect();
        assert_eq!(pairs, vec![first, repeat], "{slug} repeated targets");
    }
}

fn repeated_writer_targets(data: &SheetData) -> BTreeMap<String, BTreeSet<Vec<String>>> {
    let mut targets: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
    let mut add = |writer_key: &str, target: Vec<String>| {
        targets
            .entry(writer_key.to_string())
            .or_default()
            .insert(target);
    };
    for join in &data.writer_cells.joins {
        for html_id in &join.html_ids {
            add(&join.writer_key, vec![html_id.clone()]);
        }
    }
    for join in &data.writer_cells.peso_joins {
        for html_id in &join.html_ids {
            add(&join.writer_key, vec![html_id.clone()]);
        }
    }
    for join in &data.writer_cells.xbox_joins {
        for html_id in &join.html_ids {
            add(&join.writer_key, vec![html_id.clone()]);
        }
    }
    for join in &data.writer_cells.money_joins {
        for cell in &join.cells {
            add(
                &join.writer_key,
                [
                    cell.peso_html_id.clone(),
                    cell.cent_html_id.clone().unwrap_or_default(),
                    cell.decimal_html_id.clone().unwrap_or_default(),
                ]
                .into_iter()
                .filter(|id| !id.is_empty())
                .collect(),
            );
        }
    }
    for join in &data.writer_cells.date_joins {
        add(
            &join.writer_key,
            [
                join.mm_html_id.clone(),
                join.dd_html_id.clone().unwrap_or_default(),
                join.yyyy_html_id.clone(),
            ]
            .into_iter()
            .filter(|id| !id.is_empty())
            .collect(),
        );
    }
    targets
        .into_iter()
        .filter(|(_, targets)| targets.len() > 1)
        .collect()
}

#[test]
fn repeated_writer_target_inventory_is_committed() {
    let mut forms = 0usize;
    let mut keys = 0usize;
    for slug in bir_sheet::embedded_slugs() {
        let data = sheet(slug);
        let repeated = repeated_writer_targets(&data);
        forms += usize::from(!repeated.is_empty());
        keys += repeated.len();
    }
    assert_eq!(forms, 8, "forms with repeated writer targets");
    assert_eq!(keys, 12, "writer keys with repeated targets");
}

#[test]
fn embedded_form_layouts_to_physical_a4() {
    let data = bir_sheet::embedded_sheet("1707-2021").expect("embedded sheet");
    let filled = bir_sheet::FilledSheet::empty(&data);
    let pages = bir_sheet::layout(&filled).expect("layout");
    assert_eq!(
        pages[0].size_pt,
        [bir_sheet::PAPER_WIDTH_PT, bir_sheet::PAPER_HEIGHT_PT]
    );
}

#[test]
fn sheet_digest_inventory_matches() {
    let regenerate = std::env::var_os("BIR_SHEET_DIGEST_UPDATE").is_some();
    let mut lines = String::new();
    for slug in bir_sheet::embedded_slugs() {
        let json = fs::read_to_string(root().join("sheets").join(format!("{slug}.json"))).unwrap();
        lines.push_str(&format!(
            "{}  {:x}
",
            slug,
            Sha256::digest(json.as_bytes())
        ));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sheet-digests.txt");
    if regenerate {
        fs::write(&path, lines).unwrap();
    } else {
        assert_eq!(
            fs::read_to_string(&path).unwrap_or_default(),
            lines,
            "sheet digest inventory is stale"
        );
    }
}

#[test]
fn band_and_derived_inventory_is_committed() {
    let mut forms_with_bands = 0usize;
    let mut bands = 0usize;
    let mut templates = 0usize;
    let mut derived_joins = 0usize;
    let mut rewrites = 0usize;
    for slug in bir_sheet::embedded_slugs() {
        let data = sheet(slug);
        let form_bands: Vec<_> = data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.bands)
            .collect();
        forms_with_bands += usize::from(!form_bands.is_empty());
        bands += form_bands.len();
        templates += form_bands
            .iter()
            .filter(|band| band.template.is_some())
            .count();
        derived_joins += data.writer_cells.derived_joins.len();
        rewrites += data.writer_cells.rewrites.len();
    }
    assert_eq!(forms_with_bands, 28, "forms carrying band data");
    assert_eq!(bands, 76, "committed repeating-row bands");
    assert_eq!(templates, 61, "committed row templates");
    assert_eq!(
        derived_joins, 19,
        "committed derived joins (donor/estate, rate parts)"
    );
    assert_eq!(rewrites, 7, "committed print rewrites");
}

#[test]
fn source_indexes_pin_interleaved_print_document_order() {
    let data = sheet("1707a-2021");
    let page = &data.papers[1].pages[0];
    let caption_index = |id: &str| {
        page.captions
            .iter()
            .find(|caption| caption.id == id)
            .unwrap_or_else(|| panic!("missing caption {id}"))
            .source_index
            .expect("caption source index")
    };
    let input_index = |id: &str| {
        page.cells
            .iter()
            .flat_map(|cell| {
                cell.inputs.iter().chain(
                    cell.comb_slots
                        .iter()
                        .filter_map(|slot| slot.input.as_ref()),
                )
            })
            .find(|input| input.id == id)
            .unwrap_or_else(|| panic!("missing input {id}"))
            .source_index
            .expect("input source index")
    };
    assert_eq!(input_index("p2c17-i"), 821);
    assert_eq!(caption_index("p2t20"), 822);
    assert_eq!(input_index("p2c19-s0"), 823);
    assert_eq!(input_index("p2c76-i"), 897);
    assert_eq!(caption_index("p2t48"), 898);
    assert_eq!(input_index("p2c78-s0"), 899);
}

#[test]
fn every_sheet_validates() {
    let mut failures = Vec::new();
    for slug in bir_sheet::embedded_slugs() {
        let data = sheet(slug);
        if let Err(error) = bir_sheet::validate_sheet(&data) {
            failures.push(format!("{slug}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
