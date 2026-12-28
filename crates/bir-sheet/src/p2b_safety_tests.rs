#![cfg(test)]

use std::collections::BTreeMap;

use serde_json::Value;

use crate::continuation::{
    POPUP_SCHEDULES, detect_overflow, discover_schedules, page_prints_registry_rows,
};
use crate::model::FlowStrip;

fn parse_plain_number_id(id: &str) -> Option<(usize, usize)> {
    let rest = id.strip_prefix("continuation-s")?;
    let (schedule, rest) = rest.split_once("-r")?;
    let row = rest.strip_suffix("-number")?;
    Some((schedule.parse().ok()?, row.parse().ok()?))
}

fn parse_plain_cell_id(id: &str) -> Option<(usize, usize, usize)> {
    let rest = id.strip_prefix("continuation-s")?;
    let (schedule, rest) = rest.split_once("-r")?;
    let (row, column) = rest.split_once("-c")?;
    Some((
        schedule.parse().ok()?,
        row.parse().ok()?,
        column.parse().ok()?,
    ))
}

fn plain_cell_text(cell: &crate::model::FilledCell) -> String {
    cell.runs
        .iter()
        .map(|run| run.text.text.as_str())
        .collect::<String>()
}

fn native_plain_rows(strips: &[FlowStrip]) -> Vec<(usize, Vec<(String, String)>)> {
    let mut rows: Vec<(usize, Vec<(String, String)>)> = Vec::new();
    for strip in strips
        .iter()
        .filter(|strip| strip.kind == crate::model::FlowStripKind::Continuation)
    {
        let mut pending_row_number = None;
        for cell in &strip.cells {
            if parse_plain_number_id(&cell.cell.id).is_some() {
                pending_row_number = plain_cell_text(cell).trim().parse::<usize>().ok();
                continue;
            }
            let Some((_, _, column)) = parse_plain_cell_id(&cell.cell.id) else {
                continue;
            };
            if column == 0 || rows.is_empty() {
                rows.push((pending_row_number.unwrap_or(0), Vec::new()));
            }
            rows.last_mut()
                .expect("row just pushed")
                .1
                .push((cell.cell.writer_key.clone(), plain_cell_text(cell)));
        }
    }
    rows
}

fn native_band_cells(strips: &[FlowStrip]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for strip in strips
        .iter()
        .filter(|strip| strip.kind == crate::model::FlowStripKind::Band)
    {
        for cell in &strip.cells {
            if !cell.cell.id.starts_with("cont_s") {
                continue;
            }
            let mut runs: Vec<_> = cell.runs.iter().collect();
            runs.sort_by_key(|run| run.slot_index.unwrap_or(0));
            let text = runs
                .iter()
                .map(|run| run.text.text.as_str())
                .collect::<String>();
            out.push((cell.cell.id.clone(), cell.cell.writer_key.clone(), text));
        }
    }
    out
}

/// What the extra pages of a form print, a line each: the pages, the schedules
/// that go on, the rows of the plain tables and the cells of the copied bands.
fn extra_page_lines(
    slug: &str,
    report: &crate::continuation::OverflowReport,
    strips: &[FlowStrip],
) -> String {
    let count = |kind| strips.iter().filter(|strip| strip.kind == kind).count();
    let mut out = format!(
        "{slug}\tpages\t{}\t{}\n",
        count(crate::model::FlowStripKind::Band),
        count(crate::model::FlowStripKind::Continuation)
    );
    for schedule in &report.schedules {
        out.push_str(&format!(
            "{slug}\tschedule\t{}\t{}\t{}\n",
            schedule.heading,
            schedule.printed_capacity,
            schedule.rows.len()
        ));
    }
    for (number, cells) in native_plain_rows(strips) {
        let cells: Vec<String> = (cells.iter())
            .map(|(key, text)| format!("{key}={text}"))
            .collect();
        out.push_str(&format!("{slug}\trow\t{number}\t{}\n", cells.join("\t")));
    }
    for (id, key, text) in native_band_cells(strips) {
        if !text.is_empty() {
            out.push_str(&format!("{slug}\tcell\t{id}\t{key}\t{text}\n"));
        }
    }
    out
}

/// Three rows more than each repeatable schedule holds print on extra pages
/// exactly as `tests/extra-pages.tsv` lists them. After a change made on
/// purpose, run it once with `BIR_SHEET_EXTRA_PAGES_UPDATE=1` and read the diff.
#[test]
fn every_form_repeatable_schedule_prints_all_overflow_rows_in_flow_strips() {
    let mut failures = Vec::new();
    let mut checked_schedules = 0usize;
    let mut checked_rows = 0usize;
    let mut list = String::new();

    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let parsed: Value = serde_json::to_value(&data.writer_cells).unwrap();
        let stem_specs = discover_schedules(&parsed);
        let popup_defs: Vec<&crate::continuation::PopupScheduleDef> = POPUP_SCHEDULES
            .iter()
            .filter(|definition| definition.slug == slug)
            .collect();
        if stem_specs.is_empty() && popup_defs.is_empty() {
            continue;
        }

        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        for (schedule_index, spec) in stem_specs.iter().enumerate() {
            if popup_defs
                .iter()
                .any(|popup| popup.heading.eq_ignore_ascii_case(&spec.heading))
            {
                continue;
            }
            checked_schedules += 1;
            let min_idx = spec
                .columns
                .iter()
                .map(|column| column.start_idx)
                .min()
                .unwrap_or(1);
            let max_idx = spec
                .columns
                .iter()
                .map(|column| column.end_idx)
                .max()
                .unwrap_or(1);
            let extra_start = max_idx + 1;
            let extra_end = max_idx + 3;
            for raw_idx in min_idx..=extra_end {
                let row_num = if min_idx == 0 { raw_idx + 1 } else { raw_idx };
                for (column_index, column) in spec.columns.iter().enumerate() {
                    if raw_idx < extra_start
                        && (raw_idx < column.start_idx || raw_idx > column.end_idx)
                    {
                        continue;
                    }
                    let key = format!("{}{}", column.stem, raw_idx);
                    let is_date = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("date") || heading.contains("month")
                    };
                    let month_year = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("month/s") || heading.contains("mm/yyyy")
                    };
                    let value = if column.stem == crate::continuation::SPLIT_RATE_STEM {
                        // A percent, as the rate's narrow cell holds it.
                        format!("{}.5", 70 + row_num)
                    } else if column.is_amount {
                        format!(
                            "{}.00",
                            10_000 + schedule_index * 1000 + row_num * 17 + column_index
                        )
                    } else if month_year {
                        "01/2026".to_string()
                    } else if is_date {
                        format!("01/{:02}/2026", ((row_num + column_index) % 28) + 1)
                    } else {
                        format!("S{schedule_index}R{row_num}C{column_index}")
                    };
                    fields.insert(key, value);
                }
            }
        }

        // Where the page prints a registry entry's first rows itself (2200M,
        // 2200P, 2200S), the overflow rows are the three past them.
        for (popup_index, definition) in popup_defs.iter().enumerate() {
            checked_schedules += 1;
            let first = if page_prints_registry_rows(slug) {
                definition.printed_capacity - definition.row_num_base + 1
            } else {
                1
            };
            for n in first..first + 3 {
                let row_num = definition.row_num_base + n;
                for (column_index, column) in definition.columns.iter().enumerate() {
                    let key = column.key_template.replace("{n}", &n.to_string());
                    let is_date = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("date") || heading.contains("month")
                    };
                    let month_year = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("month/s") || heading.contains("mm/yyyy")
                    };
                    let value = if column.is_amount {
                        format!("{}.00", 50_000 + popup_index * 1000 + n * 19 + column_index)
                    } else if month_year {
                        "02/2026".to_string()
                    } else if is_date {
                        format!("02/{:02}/2026", (n % 28) + 1)
                    } else {
                        format!("P{popup_index}R{row_num}C{column_index}")
                    };
                    fields.insert(key, value);
                }
            }
        }

        let report = match detect_overflow(&data, &fields) {
            Ok(report) => report,
            Err(error) => {
                failures.push(format!("{slug}: detect_overflow error: {error}"));
                continue;
            }
        };
        if report.is_empty() {
            continue;
        }
        checked_rows += report
            .schedules
            .iter()
            .map(|schedule| schedule.rows.len())
            .sum::<usize>();
        let first_page = data
            .papers
            .first()
            .and_then(|paper| paper.pages.first())
            .expect("embedded sheet page");
        let strips = match crate::band_continuation::continuation_flow_strips_for_report(
            &data,
            &fields,
            &report,
            &[],
            first_page.width,
            first_page.height,
        ) {
            Ok(strips) => strips,
            Err(error) => {
                failures.push(format!("{slug}: continuation_flow_strips error: {error}"));
                continue;
            }
        };
        list.push_str(&extra_page_lines(slug, &report, &strips));
    }

    assert!(
        checked_schedules > 0,
        "no repeatable schedules were exercised"
    );
    assert!(checked_rows > 0, "no overflow rows were exercised");
    assert!(
        failures.is_empty(),
        "flow-strip continuation failures ({} total):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/extra-pages.tsv");
    if std::env::var_os("BIR_SHEET_EXTRA_PAGES_UPDATE").is_some() {
        std::fs::write(path, &list).unwrap();
    }
    let expected = std::fs::read_to_string(path).expect("tests/extra-pages.tsv");
    if let Some((line, (printed, listed))) =
        (list.lines().zip(expected.lines()).enumerate()).find(|(_, (a, b))| a != b)
    {
        panic!(
            "extra-pages.tsv line {}: prints {printed:?}, lists {listed:?}",
            line + 1
        );
    }
    assert_eq!(list.len(), expected.len(), "extra-pages.tsv lines");
}
