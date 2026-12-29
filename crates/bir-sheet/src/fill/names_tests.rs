//! How a cell's key and caption, or a heading's words, say what it holds:
//! an identifier, an amount, a rate, the start of a section.

use std::collections::BTreeSet;

use super::{
    branch_five, format_percentage_rate, is_amount_typed_key, is_identifier_cell,
    is_section_band_heading,
};
use crate::{NegativeStyle, embedded_sheet, embedded_slugs};

#[test]
fn section_band_heading_rule() {
    for yes in [
        "Part IV",
        "PART II",
        "Schedule 1",
        "SCHEDULE 4",
        "Part IV – Computation",
        "Schedule 1 – Gross Compensation Income and Tax Withheld",
        "Part-IV",
        "part ii",
        // 1707: the band's title repeats the bare word — still a band.
        "Schedule 3 – Schedule of Cost and Other Allowable Expenses",
        "Schedule 2 – Installment Sale",
    ] {
        assert!(is_section_band_heading(yes), "{yes} must be a heading");
    }
    for no in [
        "Particulars",
        "PARTICULARS",
        "Part-iculars",
        "Schedule 2 Item 4A and Part VII Item 5A",
        "Partial",
        "Part",
        "Schedule",
        "See Part IV",
        "Particularly",
    ] {
        assert!(!is_section_band_heading(no), "{no} must not be a heading");
    }
}

/// TINs and ATCs are identifiers, never shortened on the page: by the
/// writer key's name, else by the caption the sheet prints for the cell.
#[test]
fn tin_and_atc_cells_are_identifiers() {
    for key in [
        "frm1600PT:Pg2Sc1TIN1",
        "frm1600PT:Pg2Sc1ATC1",
        "frm1707:txtPg1I6SellerTIN0",
        "frm1801v2018:txtTINE1",
        "frm1600WP:dtSched:txtTin1",
        "frm1600WP:dtSched:drpAtcCode1",
        "frm1702RT:txtPg1Pt2SignatoryTin1",
        "frm1702RT:drpPg1I5AtcOther",
        "frm2200Av2020:txtSched1_xa_others1_Atc",
        "frm2200P:txtSched1ATC26",
        "frm1604c:tinA",
        "frm1601FQ:txtBranchCode",
        "derived:tin_digits",
        "derived:buyer_tin",
        "derived:employer1_tin",
        "derived:sched1_atc1",
        "derived:tp_atc",
        "frm1600PT:Pg2Sc1TIN1__cont_cont_s0_p0_b0_r0_p2c16",
    ] {
        assert!(is_identifier_cell(key, None), "{key}");
    }
    assert!(is_identifier_cell(
        "frm2200ANv2018:txtXGOthers1",
        Some("Schedule 1B Others (specify) row 1, ATC")
    ));
    assert!(is_identifier_cell("frm2553:txt18B", Some("18B ATC")));
    for (key, caption) in [
        (
            "derived:tp_atc_description",
            Some("18 ATC (option text beside the code)"),
        ),
        (
            "derived:atc_description",
            Some("5 ATC description (second line)"),
        ),
        (
            "derived:page_header",
            Some("Page 2 header: TIN / Taxpayer's Name"),
        ),
        (
            "txtTaxAgentNo",
            Some("Tax Agent Accreditation No. / (Indicate Title/Designation and TIN)"),
        ),
        (
            "frm2200ANv2018:txtXG021Exempt1",
            Some("ATC XG021 row, Exempt1"),
        ),
        ("frm1602Q:txtSched3TotInterest1", None),
        ("derived:crediting_month", None),
        (
            "frm1601FQ:txtNatIncPayment0",
            Some("Schedule 1 row 1, Nature of Income Payment"),
        ),
    ] {
        assert!(!is_identifier_cell(key, caption), "{key}");
    }
}

/// The capitals rule wants `TIN` or `ATC` as a word of its own, and no
/// description, check box or radio button is an identifier.
#[test]
fn identifier_capitals_need_a_word_boundary() {
    for key in [
        "frm1700:txtPg1I18STIN1",
        "frm1702MX:txtPg2Pt3TINofSignatory",
        "frm1801v2018:txtTINE1",
        "frm1606:txtTINS1",
        "frm1800v2018:txtDoneeTINA",
        "frm0605:txtATCCode",
        "frm1702MX:drpPg1I5ATCR1",
    ] {
        assert!(is_identifier_cell(key, None), "{key}");
    }
    for key in [
        "frm9999:txtTINStatus",
        "frm9999:chkTIN",
        "frm9999:txtATCDesc",
        "frm9999:txtACCOUNTING",
        "frm9999:txtACCOUNTINGPERIOD",
        "frm9999:rdoATC1",
        "frm9999:optTIN_1",
    ] {
        assert!(!is_identifier_cell(key, None), "{key}");
    }
}

#[test]
fn receipt_numbers_and_installment_counts_are_not_amount_typed() {
    // An Official Receipt number and a count of installments are
    // identifiers — one with a "." or more than 16 digits must never
    // become a money rectangle.
    assert!(!is_amount_typed_key("frm2000:sched2:txtReceipt0"));
    assert!(!is_amount_typed_key("frm2000:sched2:txtReceipt2"));
    assert!(!is_amount_typed_key("frm1606:txtTotalN"));
    assert!(!is_amount_typed_key("frm1706:txtTotalN"));
    // gross receipts and real money keys keep their money typing
    assert!(is_amount_typed_key("frm2551Qv2018:txtGrossReceipts"));
    assert!(is_amount_typed_key("frm1800v2018:TotalAmountPayable"));
}

#[test]
fn tax_money_keys_are_amount_typed_but_not_memo_or_rate() {
    // txtTax* money keys (txtTaxPayable, txtTaxDue) count as money
    // joins; the identifier lookalikes stay excluded.
    assert!(is_amount_typed_key("frm1800v2018:txtTaxPayable"));
    assert!(is_amount_typed_key("frm1801v2018:txtTaxDue_A"));
    assert!(!is_amount_typed_key("frm1702RT:txtPg1Pt3I25TaxDebitC2"));
    assert!(!is_amount_typed_key("frm1801v2018:txtTaxRate"));
}

/// A rate prints as short as it is, with its percent sign unless the sheet
/// has one beside the box.
#[test]
fn a_rate_prints_with_one_percent_sign() {
    assert_eq!(
        format_percentage_rate("5.00", false).as_deref(),
        Some("5 %")
    );
    assert_eq!(
        format_percentage_rate("2.50", false).as_deref(),
        Some("2.5 %")
    );
    assert_eq!(format_percentage_rate("15.00", true).as_deref(), Some("15"));
}

/// The print classes exactly the TIN and ATC joins listed in
/// `identifier-joins.tsv`, which the print parity test reads whole from the
/// page: a change to the classing is a change of that list. A key of the list
/// a sheet names as not printed (the header of a page that carries nothing
/// else) has no join.
#[test]
fn identifier_classing_matches_the_pinned_list() {
    let pinned: BTreeSet<(String, String)> =
        include_str!("../../../bir-core/tests/sample_payloads/fixtures/identifier-joins.tsv")
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .map(|line| {
                let (sheet, key) = line.split_once('\t').expect("sheet<TAB>key");
                (sheet.to_string(), key.to_string())
            })
            .collect();
    let mut classed = BTreeSet::new();
    let mut unprinted = BTreeSet::new();
    for slug in embedded_slugs() {
        let sheet = embedded_sheet(slug).expect("a committed sheet");
        for key in sheet
            .writer_cells
            .not_joined
            .iter()
            .flat_map(|row| &row.writer_keys)
        {
            unprinted.insert((slug.to_string(), key.clone()));
        }
        for join in &sheet.writer_cells.joins {
            if is_identifier_cell(&join.writer_key, join.printed.as_deref()) {
                classed.insert((slug.to_string(), join.writer_key.clone()));
            }
        }
    }
    assert_eq!(pinned.len(), 300);
    let pinned: BTreeSet<_> = pinned.difference(&unprinted).cloned().collect();
    assert_eq!(classed, pinned);
}

/// The forms whose official page brackets a negative amount; every other
/// one's writes a minus.
#[test]
fn negative_style_follows_the_official_form() {
    let bracketed: Vec<&str> = (embedded_slugs().into_iter())
        .filter(|slug| {
            let sheet = embedded_sheet(slug).expect("a committed sheet");
            sheet.negative_style == NegativeStyle::Parentheses
        })
        .collect();
    assert_eq!(bracketed, ["1702mx-2018c", "1702rt-2018c", "1707a-2021"]);
}

/// The boxes whose text may go on into a line the sheet makes room for are
/// exactly these: each holds what a filer specifies in words, never an
/// amount, a TIN or a date.
#[test]
fn the_boxes_that_grow_hold_specify_or_description_text() {
    const PINNED: [(&str, &[&str]); 13] = [
        ("1601c-2018", &["p1c223", "p1c225"]),
        ("1603q-2018", &["p1c181"]),
        ("1606-2018", &["p2c129"]),
        ("1700-2018", &["p2c151", "p2c153", "p2c155", "p2c157"]),
        ("1701-2018", &["p2c134", "p2c139", "p3c16", "p4c213"]),
        (
            "1701a-2018",
            &["p2c29", "p2c34", "p2c62", "p2c67", "p2c176"],
        ),
        ("1701ms-2024", &["p2c177", "p2c179"]),
        ("1701q-2018", &["p2c148", "p2c150", "p2c152"]),
        ("1702mx-2018c", &["p2c278", "p2c280"]),
        ("1706-2018", &["p2c150"]),
        ("2000-ot-2018", &["p2c99"]),
        ("2550q-2024", &["p1c205", "p2c246", "p2c248", "p2c250"]),
        ("2551q-2018", &["p1c187"]),
    ];
    let mut slugs = embedded_slugs();
    slugs.sort_unstable();
    let grows = |slug: &str| -> Vec<String> {
        let sheet = embedded_sheet(slug).expect("a committed sheet");
        (sheet.papers.iter().flat_map(|paper| &paper.pages))
            .filter_map(|page| page.rule6_layout.as_ref())
            .flat_map(|layout| &layout.rule6_fields)
            .map(|field| field.cell_id.clone())
            .collect()
    };
    let seen: Vec<(&str, Vec<String>)> = (slugs.into_iter())
        .map(|slug| (slug, grows(slug)))
        .filter(|(_, cells)| !cells.is_empty())
        .collect();
    let pinned: Vec<(&str, Vec<String>)> = (PINNED.iter())
        .map(|(slug, cells)| (*slug, cells.iter().map(ToString::to_string).collect()))
        .collect();
    assert_eq!(seen, pinned);
}

/// A branch fills its five boxes from the right: a short one gets zeros in
/// front, a longer one keeps its last five digits, and a blank one prints
/// nothing, so the sheet's own zeros stay.
#[test]
fn a_branch_fills_five_boxes() {
    for (raw, printed) in [
        ("1", Some("00001")),
        ("012", Some("00012")),
        ("12345", Some("12345")),
        ("0000012", Some("00012")),
        ("", None),
        ("-", None),
    ] {
        assert_eq!(branch_five(raw).as_deref(), printed, "{raw:?}");
    }
}
