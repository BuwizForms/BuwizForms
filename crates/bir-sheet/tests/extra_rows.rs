//! How many rows of a schedule go on past its page, and on how many pages.

use std::collections::BTreeMap;

use bir_sheet::*;

/// The rows past each schedule's page and the pages that carry them: copied
/// bands of the form, then plain tables.
fn extra(slug: &str, fields: &BTreeMap<String, String>) -> (Vec<(String, usize)>, usize, usize) {
    let data = embedded_sheet(slug).expect("embedded sheet");
    let report = detect_overflow(&data, fields).unwrap();
    let rows = (report.schedules.iter())
        .map(|schedule| (schedule.heading.clone(), schedule.rows.len()))
        .collect();
    let strips = continuation_flow_strips(&data, fields, &[], 612.0, 936.0).unwrap();
    let count = |kind| strips.iter().filter(|strip| strip.kind == kind).count();
    (
        rows,
        count(FlowStripKind::Band),
        count(FlowStripKind::Continuation),
    )
}

fn sample_2000ot_rows(count: usize) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm2000OT:txtTaxpayerName".into(), "JUANA SANTOS".into());
    for index in 0..count {
        fields.insert(
            format!("frm2000OT:sched1A:txtOCTNo{index}"),
            format!("TCT-2026-{:03}", index + 1),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{index}"),
            "1000000.00".into(),
        );
    }
    fields
}

#[test]
fn rows_of_2000ot_at_the_limit_one_over_and_several_pages_over() {
    for (count, rows, pages) in [(5, 0, 0), (6, 1, 1), (30, 25, 2)] {
        let (extra_rows, bands, plain) = extra("2000-ot-2018", &sample_2000ot_rows(count));
        let extra_rows: usize = extra_rows.iter().map(|(_, rows)| rows).sum();
        assert_eq!((extra_rows, bands, plain), (rows, pages, 0), "{count} rows");
    }
}

#[test]
fn rows_of_1707_print_in_a_copied_band_and_a_table() {
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1707:txtSellerName".into(), "JUANA SANTOS".into());
    for key in 1..=3 {
        fields.insert(
            format!("frm1707:txtPg2Pt4S2_{key}Col1"),
            format!("CORP {key}"),
        );
        fields.insert(format!("frm1707:txtPg2Pt4S2_{key}Col2"), format!("{key}00"));
        fields.insert(
            format!("frm1707:txtPg2Pt4S2_{key}Col3"),
            format!("CERT-{key}"),
        );
        fields.insert(
            format!("frm1707:txtPg2Pt4S2_{key}Col4"),
            format!("{key}0000.00"),
        );
        fields.insert(
            format!("frm1707:txtPg2Pt4S3_{key}Col1"),
            format!("EXPENSE {key}"),
        );
        fields.insert(
            format!("frm1707:txtPg2Pt4S3_{key}Col2"),
            format!("{key}500.25"),
        );
    }
    let rows = vec![("Schedule 2".to_string(), 3), ("Schedule 3".to_string(), 3)];
    assert_eq!(extra("1707-2021", &fields), (rows, 1, 1));
}
