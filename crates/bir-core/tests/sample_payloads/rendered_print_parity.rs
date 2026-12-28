//! Print parity: every official sample, printed on its sheet the way the app
//! prints it (`QueueableForm::print_field_map` into `bir_sheet::fill_sheet`),
//! must show what its official upload (`<stem>.official.xml`) holds.
//!
//! What is read is the filled sheet: the characters in a comb's boxes, the
//! value of a plain box, the peso and centavo parts of a box with a preprinted
//! point, and the plain text laid over a comb its value does not fit.
//!
//! - An amount compares as the signed number it is, centavos included:
//!   `(200,000)` equals `-200000`, `1,000.51` does not equal `1001`. An
//!   untouched amount box stays blank (form-review/RULES.md section 7), so an
//!   official zero may print blank. An amount is never cut with "...".
//! - A TIN compares by its digits, and where the print adds dashes they sit
//!   where the official TIN has them (`123-456-788-000`): `AAA-BBB-CCC-rest`,
//!   or the upload's own dash positions when the upload is dashed.
//! - A rate printed with its percent sign (`5 %`) compares as the number.
//! - A date prints two digits a month and a day: `1/5/2021` in the upload is
//!   `01/05/2021` on paper, and no other day.
//! - Any other text compares exactly, except for case (the print writes BIR
//!   capital letters, as the official `capital()` does, and keeps an e-mail
//!   as typed) and line breaks (a long text takes two lines).
//!
//! Covered: every `joins`, `money_joins`, `peso_joins`, `date_joins` and
//! `xbox_joins` row of the sheet's writer cells, every input named by its
//! key, the 1800/1801 joins ([`DONOR_ESTATE`]), the derived combs (each
//! printed `derived:` value against the print map, and the derived amounts of
//! 1700, 1701A, 1701-MS, 1702-EX and 1702Q against the upload control they
//! show), and the rows a table grows for entries past the form's own: each of
//! their cells prints the upload's value for its key. (The upload's values no
//! box prints are listed by sample in `bir-sheet`'s golden fills.) The only keys not compared are the [`ALLOWED`]
//! exceptions, each with its reason.

use crate::{
    frozen_slug_for_sample, is_currency_text, norm_numeric, official_amount_keys, official_samples,
    parse_official_xml_fields, prints_the_date, samples_dir,
};
use bir_sheet::{FilledCell, FilledSheet};
use std::collections::{BTreeMap, BTreeSet};

/// One printed input: its comb slot (if any) and the text it shows.
#[derive(Clone, Debug)]
struct Input {
    slot: Option<usize>,
    value: String,
}

/// What a set of pages prints, cell by cell.
#[derive(Default)]
struct Printed {
    /// Inputs by `name` (and by `#id` where the id is not the name).
    inputs: BTreeMap<String, Vec<Input>>,
    /// A box with a preprinted point: its peso and centavo parts.
    decimal: BTreeMap<String, (String, String)>,
    /// The plain text laid over a comb its value does not fit.
    overflow: BTreeMap<String, String>,
    /// Every cell of a row a table grew: its id and the key it prints.
    grown: Vec<(String, String)>,
    /// The size of each amount laid over the boxes of a comb, or smaller than
    /// its box's own type.
    sized_amounts: Vec<(f64, String)>,
}

/// The form's own cell a cell of the filled sheet repeats: `p2c34` of the row a
/// table added under it, or of the header of a page carried on.
fn own_id(cell: &str) -> &str {
    let digits = |from: usize| {
        let rest = cell.as_bytes()[from..].iter();
        from + rest.take_while(|b| b.is_ascii_digit()).count()
    };
    let page = digits(1);
    if cell.starts_with('p') && cell[page..].starts_with('c') {
        &cell[..digits(page + 1)]
    } else {
        cell
    }
}

impl Printed {
    fn of(paper: &FilledSheet) -> Self {
        let mut out = Printed::default();
        let cells = (paper.papers.iter().flat_map(|paper| &paper.pages)).flat_map(|p| &p.cells);
        for cell in cells {
            out.add(cell);
        }
        out
    }

    fn add(&mut self, printed: &FilledCell) {
        let cell = &printed.cell;
        if cell.id != own_id(&cell.id) && !cell.writer_key.is_empty() {
            self.grown.push((cell.id.clone(), cell.writer_key.clone()));
        }
        // A cell of plain boxes has a run a character, each with its box's number.
        let plain = cell.comb_slots.is_empty();
        let mut lines: Vec<_> = (printed.runs.iter())
            .filter(|run| plain || run.slot_index.is_none())
            .collect();
        lines.sort_by(|a, b| (a.text.y.total_cmp(&b.text.y)).then(a.text.x.total_cmp(&b.text.x)));
        let part = |end: &str| {
            let run = lines
                .iter()
                .find(|run| run.input_id.as_deref().is_some_and(|id| id.ends_with(end)));
            run.map(|run| run.text.text.clone())
        };
        if let (Some(peso), Some(cents)) = (part("-peso"), part("-cents")) {
            self.decimal.insert(cell.id.clone(), (peso, cents));
            return;
        }
        // The boxes of one cell hold a character each; a text's lines are under one another.
        let between = if cell.inputs.len() > 1 { "" } else { "\n" };
        let whole = lines
            .iter()
            .map(|run| run.text.text.as_str())
            .collect::<Vec<_>>()
            .join(between);
        let mut inputs = Vec::new();
        for slot in &cell.comb_slots {
            let run = printed
                .runs
                .iter()
                .find(|run| run.slot_index == Some(slot.index));
            // A slot that takes no character is the preprinted point's column.
            if slot.input.is_none() && run.is_none() {
                continue;
            }
            let value = run.map(|run| run.text.text.clone()).unwrap_or_default();
            let input = Input {
                slot: Some(slot.index as usize),
                value,
            };
            if let Some(name) = slot.input.as_ref().map(|input| &input.name)
                && *name != cell.field_name
                && !name.is_empty()
            {
                self.inputs
                    .entry(name.clone())
                    .or_default()
                    .push(input.clone());
            }
            inputs.push(input);
        }
        if inputs.is_empty() {
            let input = Input {
                slot: None,
                value: whole,
            };
            for named in &cell.inputs {
                // One box of a cell that holds several is named by its own id.
                let own = lines
                    .iter()
                    .find(|run| run.input_id.as_deref() == Some(&named.id));
                let value = own.map(|run| run.text.text.clone()).unwrap_or_default();
                if let Some(run) = own.filter(|run| run.text.size + 0.01 < named.style.size)
                    && norm_numeric(&value).is_some()
                {
                    self.sized_amounts.push((run.text.size, value.clone()));
                }
                self.inputs
                    .insert(named.id.clone(), vec![Input { slot: None, value }]);
                if !named.name.is_empty() && named.name != cell.field_name {
                    self.inputs
                        .entry(named.name.clone())
                        .or_default()
                        .push(input.clone());
                }
            }
            inputs.push(input);
        } else if !whole.is_empty() {
            for run in &lines {
                let value = run.text.text.trim();
                if norm_numeric(value).is_some() {
                    self.sized_amounts.push((run.text.size, value.to_string()));
                }
            }
            self.overflow.insert(cell.id.clone(), whole);
        }
        self.inputs.insert(cell.id.clone(), inputs);
    }

    fn slots(&self, cell: &str) -> Vec<Input> {
        let mut slots = self.inputs.get(cell).cloned().unwrap_or_default();
        slots.sort_by_key(|input| input.slot.unwrap_or(usize::MAX));
        slots
    }

    /// What prints over cell (or stamped name) `cell`: its boxes in slot
    /// order (a point where the comb leaves a point column before its last
    /// two boxes), else the rectangle laid over it.
    fn cell(&self, cell: &str) -> String {
        if let Some((peso, cents)) = self.decimal.get(cell) {
            return format!("{peso}.{cents}");
        }
        let slots = self.slots(cell);
        let indices: Option<Vec<usize>> = slots.iter().map(|input| input.slot).collect();
        let gaps: Vec<usize> = indices
            .as_deref()
            .map(|indices| {
                (1..indices.len())
                    .filter(|&k| indices[k] != indices[k - 1] + 1)
                    .collect()
            })
            .unwrap_or_default();
        let mut boxes = String::new();
        let point_at = match gaps.as_slice() {
            [gap] if slots.len() - gap == 2 => Some(*gap),
            _ => None,
        };
        for (offset, input) in slots.iter().enumerate() {
            if Some(offset) == point_at && !boxes.trim().is_empty() {
                boxes.push('.');
            }
            boxes.push_str(&input.value);
        }
        if !boxes.trim().is_empty() {
            return boxes;
        }
        self.overflow.get(cell).cloned().unwrap_or(boxes)
    }

    /// An amount comb whose last two boxes take the centavos (a money join's
    /// `decimal_html_id`).
    fn decimal_comb(&self, cell: &str) -> String {
        let slots = self.slots(cell);
        let boxes: String = slots.iter().map(|input| input.value.as_str()).collect();
        if boxes.trim().is_empty() {
            return self.overflow.get(cell).cloned().unwrap_or_default();
        }
        let split = slots.len().saturating_sub(2);
        let peso: String = slots[..split].iter().map(|i| i.value.as_str()).collect();
        let cents: String = slots[split..].iter().map(|i| i.value.as_str()).collect();
        format!("{}.{}", peso.trim(), cents.trim())
    }
}

/// An item's caption without the line it names: "9 Registered Address" of
/// "9 Registered Address (line 2)", ", line 2", "(second line)".
fn item_of(caption: &str) -> &str {
    let named = |at: usize| caption[at..].contains("line");
    match caption.rfind([',', '(']) {
        Some(at) if named(at) => caption[..at].trim_end(),
        _ => caption,
    }
}

/// The combs an item's text runs over, a line each: joins whose captions name
/// the lines of one item, in the sheet's order.
fn stacked_lines(data: &bir_sheet::SheetData) -> Vec<Vec<String>> {
    let joins = || (data.writer_cells.joins.iter()).filter(|join| join.html_ids.len() == 1);
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for join in joins() {
        let caption = join.printed.as_deref().unwrap_or_default();
        let lines = groups.entry(item_of(caption)).or_default();
        // Two boxes under one caption that names no line are two values.
        if lines.is_empty() || item_of(caption) != caption {
            lines.push(join.html_ids[0].clone());
        }
    }
    groups.into_values().filter(|ids| ids.len() > 1).collect()
}

/// How a value is compared.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Amount,
    Tin,
    Text,
}

fn kind_of(key: &str, official: &str, amounts: &BTreeSet<String>) -> Kind {
    if amounts.contains(key) || is_currency_text(official) {
        Kind::Amount
    } else if key.to_ascii_uppercase().contains("TIN")
        && !official.contains(|c: char| c.is_alphabetic())
    {
        Kind::Tin
    } else {
        Kind::Text
    }
}

/// The smallest type (pt) an amount prints in on each sheet over the 79
/// official samples (`RENDERED_PARITY_DUMP=1` prints them): the sheets
/// where some sample amount is sized (laid over a comb, or in a box it does
/// not fit at its own size); on every other sheet each sample amount prints
/// at its box's own size. A sheet missing here, or an amount smaller than its
/// entry, fails the parity test.
const SMALLEST_AMOUNT_PT: &[(&str, f64)] = &[
    ("0605-1999", 9.0),
    ("1606-2018", 8.52),
    ("1700-2018", 9.0),
    ("1701-2018", 8.48),
    ("1701a-2018", 9.0),
    ("1701ms-2024", 9.0),
    ("1701q-2018", 9.0),
    ("1702ex-2018", 9.0),
    ("1702mx-2018c", 7.84),
    ("1800-2018", 8.55),
    ("1801-2018", 7.99),
    ("2000-ot-2018", 8.44),
    ("2200m-2018", 8.36),
    ("2200p-2020", 6.84),
    ("2200s-2018", 8.68),
    ("2550m-2007", 8.1),
    ("2552-2018", 8.36),
    ("2553-1999", 9.0),
];

/// The TIN and ATC joins (sheet, writer key), pinned in
/// `fixtures/identifier-joins.tsv`: read whole from the page, never
/// shortened.
fn pinned_identifiers() -> BTreeSet<(String, String)> {
    include_str!("fixtures/identifier-joins.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| {
            let (sheet, key) = line.split_once('\t').expect("sheet<TAB>key");
            (sheet.to_string(), key.to_string())
        })
        .collect()
}

/// A count printed in digit boxes.
fn is_attachment_count(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    matches!(
        key.rsplit(':').next().unwrap_or(&key),
        "txtsheets"
            | "txtnosheets"
            | "txtnoofsheets"
            | "txtpg1i3nosheets"
            | "txtpg1i3noofsheets"
            | "txtpg1i4nosheets"
            | "txtpg1i4noofsheets"
            | "txti3sheets"
            | "txtpg1p2i23numofattachments"
            | "txtpg1pt2pagesfilled"
    )
}

/// `digits` dashed the way a TIN is: `AAA-BBB-CCC-rest`.
fn dashed_tin(digits: &str) -> String {
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && i % 3 == 0 && i <= 9 {
            out.push('-');
        }
        out.push(ch);
    }
    out
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn rate_number(s: &str) -> Option<f64> {
    let s = s.trim();
    let body = s.strip_suffix('%')?.trim();
    norm_numeric(body)
}

/// Whether `printed` shows `official` (see the module docs).
fn shows(official: &str, printed: &str, kind: Kind) -> bool {
    let off = official.trim();
    let prt = printed.trim();
    if off == prt {
        return true;
    }
    if (off == "true" && prt == "X") || (off == "false" && prt.is_empty()) {
        return true;
    }
    if let (Some(a), Some(b)) = (norm_numeric(off), rate_number(prt)) {
        return (a - b).abs() < 1e-9;
    }
    match kind {
        Kind::Amount => {
            if prt.contains("...") || prt.contains('\u{2026}') {
                return false;
            }
            match (norm_numeric(off), norm_numeric(prt)) {
                (Some(a), _) if a == 0.0 && prt.is_empty() => true,
                (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                _ => false,
            }
        }
        Kind::Tin => {
            let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
            // In a narrow column the branch code takes a line of its own.
            let prt = prt.replace('\n', "");
            if digits(off) != digits(&prt)
                || !prt
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '-' || c == ' ')
            {
                return false;
            }
            if !prt.contains(['-', ' ']) {
                return true;
            }
            let expected = if off.contains('-') {
                off.to_string()
            } else {
                dashed_tin(&digits(off))
            };
            prt.replace(' ', "") == expected
        }
        Kind::Text => {
            squash(off).eq_ignore_ascii_case(&squash(prt))
                || off
                    .replace(char::is_whitespace, "")
                    .eq_ignore_ascii_case(&prt.replace(char::is_whitespace, ""))
        }
    }
}

/// Reviewed exceptions: `(sheet, key, reason)`. No other key is skipped.
const ALLOWED: &[(&str, &str, &str)] = &[
    (
        "1604c-2018",
        "frm1604c:txtYear",
        "the sheet preprints \"20\" before the year's two boxes (\"For the Year (20YY)\")",
    ),
    (
        "1604e-2018",
        "frm1604e:txtYear",
        "the sheet preprints \"20\" before the year's two boxes (\"For the Year (20YY)\")",
    ),
    (
        "1800-2018",
        "frm1800v2018:txtYear",
        "item 1 \"Date of Donation (MM/DD/YY)\": the year's box is two digits (YY)",
    ),
    (
        "1702rt-2018c",
        "frm1702RT:drpPg1I5AtcOther",
        "the upload serializes the disabled \"Other ATC\" select's default IC010 when no other \
         ATC is elected; the box stays blank",
    ),
    (
        "2200an-2018",
        "frm2200ANv2018:txtXGOthers1",
        "the sheet preprints \"XG\" in the box; the ATC's number follows it",
    ),
    (
        "2200an-2018",
        "frm2200ANv2018:txtXGOthers2",
        "the sheet preprints \"XG\" in the box; the ATC's number follows it",
    ),
    (
        "1701-2018",
        "frm1701:txtPg2I2SpouseRDOCode",
        "with the spouse column closed the upload writes 000; the box stays blank",
    ),
];

fn allowed(slug: &str, key: &str, official: &str, printed: &str) -> bool {
    ALLOWED.iter().any(|(sheet, k, _)| {
        *sheet == slug
            && *k == key
            && match key {
                "frm1702RT:drpPg1I5AtcOther" => official == "IC010" && printed.is_empty(),
                "frm2200ANv2018:txtXGOthers1" | "frm2200ANv2018:txtXGOthers2" => {
                    official.strip_prefix("XG") == Some(printed)
                }
                "frm1701:txtPg2I2SpouseRDOCode" => official == "000" && printed.is_empty(),
                _ => official.len() == 4 && printed.trim() == &official[2..],
            }
    })
}

/// The upload control a derived amount comb shows, where the print map
/// derives it from one.
fn derived_amount_source(slug: &str, key: &str) -> Option<String> {
    let name = key.strip_prefix("derived:")?;
    match slug {
        "1700-2018" => {
            if name == "amount_36" {
                return Some("frm1700:txtPg1I36".into());
            }
            if let Some(rest) = name.strip_prefix("amount_sched1_") {
                let (row, column) = rest.split_at(rest.len() - 1);
                let control = match column {
                    "c" => "c_{}REG",
                    "d" => "d_{}CIFR",
                    "e" => "e_{}TW",
                    _ => return None,
                };
                return Some(format!(
                    "frm1700:txtPg2ISched1{}",
                    control.replace("{}", row)
                ));
            }
            let rest = name.strip_prefix("amount_")?;
            let (item, column) = rest.split_at(rest.len() - 1);
            let item: u32 = item.parse().ok()?;
            // The sheet prints item 31 Surcharge and item 32 Interest; the
            // page's controls are the other way round (form_1700.rs).
            let item = match item {
                31 => 32,
                32 => 31,
                n => n,
            };
            let page = if item <= 36 { 1 } else { 2 };
            Some(format!("frm1700:txtPg{page}I{item}{column}"))
        }
        "1701a-2018" => {
            let rest = name.strip_prefix("amount_")?;
            Some(format!("frm1701A:txt{rest}"))
        }
        "1701ms-2024" => {
            let control = match name {
                "aggregate" => Some("txtAggregateAmountPayable30a"),
                "refund_amount" => Some("txtToBeRefunded1"),
                "tcc_amount" => Some("txtToBeIssued1"),
                "carry_over_amount" => Some("txtToBeCarried1"),
                _ => None,
            };
            if let Some(control) = control {
                return Some(format!("frm1701MS:{control}"));
            }
            let (side, rest) = name.split_once('_')?;
            let suffix = match side {
                "tp" => 0,
                "sp" => 1,
                _ => return None,
            };
            FORM_1701MS_AMOUNTS
                .iter()
                .find(|(print, _)| *print == rest)
                .map(|(_, controls)| format!("frm1701MS:{}", controls[suffix]))
        }
        "1702ex-2018" => name
            .strip_prefix("amount:")
            .map(|control| format!("frm1702EX:{control}")),
        "1702q-2018" => {
            if name.starts_with("Sched") || name.starts_with("txtTax") {
                Some(format!("frm1702q:{name}"))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// form_1701ms.rs `print_amounts` keys with the `page_amounts` controls they
/// print (taxpayer, spouse), in the same order.
const FORM_1701MS_AMOUNTS: &[(&str, [&str; 2])] = &[
    ("p2_19", ["txtIncomeTaxDueNo19a", "txtIncomeTaxDueNo19b"]),
    ("p2_20", ["txtShareOfOtherNo20a", "txtShareOfOtherNo20b"]),
    (
        "p2_21",
        ["txtNetSpecialRateNo21a", "txtNetSpecialRateNo21b"],
    ),
    (
        "p2_22",
        ["txtIncomeTaxRegularNo22a", "txtIncomeTaxRegularNo22b"],
    ),
    (
        "p2_23",
        ["txtTotalIncomeTaxDueNo23a", "txtTotalIncomeTaxDueNo23b"],
    ),
    (
        "p2_24",
        [
            "txtTotalTaxCreditsPartIINo24a",
            "txtTotalTaxCreditsPartIINo24b",
        ],
    ),
    ("p2_25", ["txtTaxPayableNo25a", "txtTaxPayableNo25b"]),
    ("p2_26", ["txtTaxDueAllowedNo26a", "txtTaxDueAllowedNo26b"]),
    ("p2_27", ["txtAmountPayableNo27a", "txtAmountPayableNo27b"]),
    ("p2_28a", ["txtSurchangeNo28a", "txtSurchangeNo28b"]),
    ("p2_28b", ["txtInterestNo28a", "txtInterestNo28b"]),
    ("p2_28c", ["txtCompromise28a", "txtCompromise28b"]),
    (
        "p2_28d",
        ["txtTotalPenaltiesNo28a", "txtTotalPenaltiesNo28b"],
    ),
    (
        "p2_29",
        ["txtTotalAmountPayableNo29a", "txtTotalAmountPayableNo29b"],
    ),
    ("p4_1", ["txtGrossa", "txtGrossb"]),
    ("p4_2", ["txtLessNonTaxablea", "txtLessNonTaxableb"]),
    (
        "p4_3",
        [
            "txtTaxableCompensationIncomea",
            "txtTaxableCompensationIncomeb",
        ],
    ),
    ("p4_4", ["txtTaxpayerNo4a", "txtTaxpayerNo4b"]),
    ("p4_5", ["txtSalesRevenueNo5a", "txtSalesRevenueNo5b"]),
    ("p4_6", ["txtSalesReturnsNo6a", "txtSalesReturnsNo6b"]),
    (
        "p4_7",
        [
            "txtTaxableCompensationIncomeNo7a",
            "txtTaxableCompensationIncomeNo7b",
        ],
    ),
    ("p4_8", ["txtCostofSalesNo8a", "txtCostofSalesNo8b"]),
    ("p4_9", ["txtGrossIncomeNo9a", "txtGrossIncomeNo9b"]),
    (
        "p4_10a",
        [
            "txtAllowableItemizedDeductionsNo10a",
            "txtAllowableItemizedDeductionsNo10aSpouse",
        ],
    ),
    (
        "p4_10b",
        ["txtSpecialAllowableNo10a", "txtSpecialAllowableNo10b"],
    ),
    (
        "p4_10c",
        ["txtNetOperatingLossNo10a", "txtNetOperatingLossNo10b"],
    ),
    (
        "p4_10d",
        [
            "txtTotalAllowableItemixedDeductionsNo10a",
            "txtTotalAllowableItemixedDeductionsNo10b",
        ],
    ),
    (
        "p4_11",
        ["txtOptionalDeductionNo11a", "txtOptionalDeductionNo11b"],
    ),
    ("p4_12", ["txtNetIncomeLossNo12a", "txtNetIncomeLossNo12b"]),
    (
        "p4_13",
        ["txtNonOperatingIncomeNo13a", "txtNonOperatingIncomeNo13b"],
    ),
    (
        "p4_14",
        [
            "txtTaxableIncomeBusinesNo14a",
            "txtTaxableIncomeBusinesNo14b",
        ],
    ),
    (
        "p4_15",
        [
            "txtCompensationBusinessNo15a",
            "txtCompensationBusinessNo15b",
        ],
    ),
    ("p4_17", ["txtTaxDueSpeciala", "txtTaxDueSpecialb"]),
    (
        "p4_18a",
        ["TotalTaxDueCompensationATP", "TotalTaxDueCompensationASP"],
    ),
    (
        "p4_18b",
        ["TotalTaxDueCompensationBTP", "TotalTaxDueCompensationBSP"],
    ),
    (
        "p4_19",
        ["txtSalesRevenuesFeesANo19a", "txtSalesRevenuesFeesANo19b"],
    ),
    (
        "p4_20",
        [
            "txtOtherNonOperatingIncomeNo20a",
            "txtOtherNonOperatingIncomeNo20b",
        ],
    ),
    ("p4_21", ["txtTotalIncomeNo21a", "txtTotalIncomeNo21b"]),
    ("p4_22", ["txtLess22A", "txtLess22B"]),
    (
        "p4_23",
        ["txtTaxableIncomeLoss23A", "txtTaxableIncomeLoss23B"],
    ),
    (
        "p4_24",
        ["txtTaxDueBusinessIncome24A", "txtTaxDueBusinessIncome24B"],
    ),
    (
        "p4_25",
        [
            "txtCompensationBusinessNo25a",
            "txtCompensationBusinessNo25b",
        ],
    ),
    ("p5_1", ["txtPriorYearsNo1a", "txtPriorYearsNo1b"]),
    ("p5_2", ["txtTaxPaymentsNo2a", "txtTaxPaymentsNo2b"]),
    ("p5_3", ["txtCreditableTaxNo3a", "txtCreditableTaxNo3b"]),
    (
        "p5_4",
        [
            "txtCreditableFourthQuarterNo4a",
            "txtCreditableFourthQuarterNo4b",
        ],
    ),
    (
        "p5_5",
        ["txtCreditableForm2316No5a", "txtCreditableForm2316No5b"],
    ),
    (
        "p5_6",
        [
            "txtTaxPaidPreviouslyFiledNo6a",
            "txtTaxPaidPreviouslyFiledNo6b",
        ],
    ),
    (
        "p5_7",
        ["txtForeignTaxCreditsNo7a", "txtForeignTaxCreditsNo7b"],
    ),
    (
        "p5_8",
        ["txtSpecialTaxCreditsNo8a", "txtSpecialTaxCreditsNo8b"],
    ),
    (
        "p5_9",
        ["txtOtherCreditsPaymentsNo9a", "txtOtherCreditsPaymentsNo9b"],
    ),
    (
        "p5_10",
        [
            "txtTotalTaxCreditsPaymentsPartVNo10a",
            "txtTotalTaxCreditsPaymentsPartVNo10b",
        ],
    ),
    (
        "p6_1",
        ["totalTaxReliefAvailmentA", "totalTaxReliefAvailmentB"],
    ),
];

struct Check<'a> {
    stem: &'a str,
    slug: &'a str,
    failures: Vec<String>,
    checked: usize,
    dump: bool,
}

impl Check<'_> {
    fn compare(&mut self, what: &str, key: &str, official: &str, printed: &str, kind: Kind) {
        self.checked += 1;
        let ok = shows(official, printed, kind)
            || prints_the_date(key, official, printed)
            || allowed(self.slug, key, official, printed);
        if self.dump || !ok {
            let line = format!(
                "{} ({}) {what} {key}: official={official:?} printed={printed:?}",
                self.stem, self.slug
            );
            if ok {
                println!("ok   {line}");
            } else {
                self.failures.push(line);
            }
        }
    }
}

#[test]
fn every_official_sample_prints_its_upload_on_the_rendered_sheet() {
    let dump = std::env::var_os("RENDERED_PARITY_DUMP").is_some();
    let mut failures = Vec::new();
    let mut checked = 0;
    let samples = official_samples();
    let identifiers = pinned_identifiers();
    let mut smallest: BTreeMap<&str, (f64, String)> = BTreeMap::new();
    for (stem, map) in &samples {
        let slug = frozen_slug_for_sample(stem);
        let xml = std::fs::read_to_string(samples_dir().join(format!("{stem}.official.xml")))
            .expect("official xml");
        let official = parse_official_xml_fields(&xml);
        let get = |key: &str| official.get(key).map(String::as_str).unwrap_or("");
        let amounts = official_amount_keys(slug);
        let data = bir_sheet::embedded_sheet(slug).expect("a committed sheet");
        let paper = bir_sheet::fill_sheet(&data, map).expect("the sheet fills");
        let printed = Printed::of(&paper);
        let mut check = Check {
            stem,
            slug,
            failures: Vec::new(),
            checked: 0,
            dump,
        };
        let wc = serde_json::to_value(&data.writer_cells).expect("writer cells");
        let rows = |section: &str| wc[section].as_array().cloned().unwrap_or_default();
        let ids = |row: &serde_json::Value, one: &str, many: &str| -> Vec<String> {
            match (row.get(one).filter(|id| !id.is_null()), row.get(many)) {
                (Some(id), _) => vec![id.as_str().unwrap().to_string()],
                (_, Some(list)) => list
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect(),
                _ => Vec::new(),
            }
        };
        let money_cells = |row: &serde_json::Value| row["cells"].as_array().cloned().unwrap();
        let text = |cell: &serde_json::Value, id: &str| cell[id].as_str().map(str::to_string);
        let pesos_and_cents = |row: &serde_json::Value| -> Vec<(String, String)> {
            (money_cells(row).iter())
                .filter_map(|c| Some((text(c, "peso_html_id")?, text(c, "cent_html_id")?)))
                .collect()
        };
        let decimals = |row: &serde_json::Value| -> Vec<String> {
            (money_cells(row).iter())
                .filter_map(|cell| text(cell, "decimal_html_id"))
                .collect()
        };
        let mut covered: BTreeSet<String> = BTreeSet::new();

        // Stacked lines (an address over two combs): the item compares whole.
        let joins = rows("joins");
        let key_of_cell: BTreeMap<String, String> = joins
            .iter()
            .flat_map(|row| {
                let key = row["writer_key"].as_str().unwrap().to_string();
                ids(row, "html_id", "html_ids")
                    .into_iter()
                    .map(move |cell| (cell, key.clone()))
            })
            .collect();
        let mut stacked_cells: BTreeSet<String> = BTreeSet::new();
        for group in stacked_lines(&data) {
            let keys: Vec<&String> = group.iter().filter_map(|c| key_of_cell.get(c)).collect();
            if keys.iter().any(|k| k.starts_with("derived:")) || keys.len() != group.len() {
                continue;
            }
            stacked_cells.extend(group.iter().cloned());
            let off: String = keys.iter().map(|k| get(k)).collect::<Vec<_>>().join("");
            let prt = group
                .iter()
                .map(|cell| printed.cell(cell))
                .collect::<Vec<_>>()
                .join(" ");
            let off = off.replace(char::is_whitespace, "");
            let prt_squashed = prt.replace(char::is_whitespace, "");
            check.compare("stacked", keys[0], &off, &prt_squashed, Kind::Text);
            covered.extend(keys.into_iter().cloned());
        }

        // 1. Text joins.
        for row in &joins {
            let key = row["writer_key"].as_str().unwrap();
            covered.insert(key.to_string());
            for cell in ids(row, "html_id", "html_ids") {
                if stacked_cells.contains(&cell) {
                    continue;
                }
                // An identifier (a TIN, an ATC) is never cut.
                let shown = printed.cell(&cell);
                if identifiers.contains(&(slug.to_string(), key.to_string())) {
                    let cut = if shown.contains("...") {
                        shown.as_str()
                    } else {
                        ""
                    };
                    check.compare(
                        &format!("identifier printed whole -> {cell}"),
                        key,
                        "",
                        cut,
                        Kind::Text,
                    );
                }
                if key.starts_with("derived:") {
                    let value = map.get(key).map(String::as_str).unwrap_or("");
                    // A nine-box TIN comb before a preprinted branch prints
                    // the nine digits; a non-zero branch prints over the
                    // preprinted 00000.
                    let shown = if value.len() == 14
                        && shown.len() == 9
                        && value.ends_with("00000")
                        && value.starts_with(shown.as_str())
                    {
                        value.to_string()
                    } else {
                        shown.clone()
                    };
                    let kind = if key.to_ascii_lowercase().contains("tin") {
                        Kind::Tin
                    } else if norm_numeric(value).is_some() || norm_numeric(&shown).is_some() {
                        Kind::Amount
                    } else {
                        Kind::Text
                    };
                    check.compare("derived", key, value, &shown, kind);
                    if let Some(source) = derived_amount_source(slug, key) {
                        check.compare(
                            &format!("derived amount ({source})"),
                            key,
                            get(&source),
                            &shown,
                            Kind::Amount,
                        );
                        covered.insert(source);
                    }
                    continue;
                }
                let off = get(key);
                // An attachment count fills the sheet's digit boxes (`00` in
                // three boxes prints `000`): the same count. A whole amount of
                // the upload prints as one, with its commas and centavos.
                let kind = if is_attachment_count(key) || is_currency_text(&shown) {
                    Kind::Amount
                } else {
                    kind_of(key, off, &amounts)
                };
                check.compare(&format!("join -> {cell}"), key, off, &shown, kind);
            }
        }

        // 2. Money joins.
        for row in rows("money_joins") {
            let key = row["writer_key"].as_str().unwrap();
            covered.insert(key.to_string());
            let pesos = pesos_and_cents(&row);
            let off = get(key);
            let value = if key.starts_with("derived:") {
                map.get(key).map(String::as_str).unwrap_or("")
            } else {
                off
            };
            for (peso, cent) in &pesos {
                let p = printed.cell(peso);
                let c = printed.cell(cent);
                let shown = if c.trim().is_empty()
                    && !p.trim().is_empty()
                    && printed.overflow.contains_key(peso.as_str())
                {
                    p
                } else if p.trim().is_empty() && c.trim().is_empty() {
                    String::new()
                } else {
                    format!("{}.{}", p.trim(), c.trim())
                };
                check.compare(
                    &format!("money -> {peso}+{cent}"),
                    key,
                    value,
                    &shown,
                    Kind::Amount,
                );
            }
            for cell in decimals(&row) {
                let shown = printed.decimal_comb(&cell);
                check.compare(
                    &format!("money -> {cell}"),
                    key,
                    value,
                    &shown,
                    Kind::Amount,
                );
            }
        }

        // 3. Whole-peso joins.
        for row in rows("peso_joins") {
            let key = row["writer_key"].as_str().unwrap();
            covered.insert(key.to_string());
            for cell in ids(&row, "html_id", "html_ids") {
                let shown = printed.cell(&cell);
                check.compare(
                    &format!("peso -> {cell}"),
                    key,
                    get(key),
                    &shown,
                    Kind::Amount,
                );
            }
        }

        // 4. Dates.
        for row in rows("date_joins") {
            let key = row["writer_key"].as_str().unwrap();
            covered.insert(key.to_string());
            let part = |field: &str| {
                row.get(field)
                    .and_then(|v| v.as_str())
                    .map(|cell| printed.cell(cell).trim().to_string())
            };
            let mm = part("mm_html_id").unwrap_or_default();
            let dd = part("dd_html_id");
            let yyyy = part("yyyy_html_id").unwrap_or_default();
            let shown = match dd {
                _ if mm.is_empty() && yyyy.is_empty() => String::new(),
                Some(dd) => format!("{mm}/{dd}/{yyyy}"),
                None => format!("{mm}/{yyyy}"),
            };
            // A date compares part by part as numbers: the boxes hold two
            // digits for the month (`1/01/2025` prints `01/01/2025`).
            let parts = |date: &str| -> Vec<Option<u32>> {
                date.trim()
                    .split('/')
                    .map(|part| part.trim().parse().ok())
                    .collect()
            };
            let off = get(key);
            let same = !off.trim().is_empty() && parts(off) == parts(&shown);
            check.compare(
                "date",
                key,
                off,
                if same { off } else { &shown },
                Kind::Text,
            );
        }

        // 5. Boxes ticked with an X.
        for row in rows("xbox_joins") {
            let key = row["writer_key"].as_str().unwrap();
            covered.insert(key.to_string());
            let value = if key.starts_with("derived:") {
                map.get(key).map(String::as_str).unwrap_or("")
            } else {
                get(key)
            };
            let on = matches!(value.trim(), "true" | "TRUE" | "1" | "Y" | "y" | "X" | "x");
            for cell in ids(&row, "html_id", "html_ids") {
                let shown = printed.cell(&cell);
                check.compare(
                    &format!("xbox -> {cell}"),
                    key,
                    if on { "true" } else { "false" },
                    if shown.trim() == "X" { "X" } else { "" },
                    Kind::Text,
                );
            }
        }

        // 6. Stamped inputs (`name=` the writer key).
        for name in printed.inputs.keys() {
            if covered.contains(name) || !official.contains_key(name) {
                continue;
            }
            covered.insert(name.clone());
            let off = get(name);
            let kind = kind_of(name, off, &amounts);
            check.compare("stamped", name, off, &printed.cell(name), kind);
        }

        // 7. The joins of 1800 and 1801 that make one text of several keys.
        for (sheet, cell, keys, how) in DONOR_ESTATE {
            if *sheet != slug {
                continue;
            }
            covered.extend(keys.iter().map(|k| k.to_string()));
            let shown = printed.cell(cell);
            match *how {
                "tick" => {
                    let on = get(keys[0]) == "true";
                    check.compare(
                        &format!("sheet join -> {cell}"),
                        keys[0],
                        if on { "true" } else { "false" },
                        if shown.trim() == "X" { "X" } else { "" },
                        Kind::Text,
                    );
                }
                "date" => {
                    let parts: Vec<String> = keys
                        .iter()
                        .enumerate()
                        .map(|(i, k)| {
                            let v = get(k).trim().to_string();
                            if v.chars().all(|c| c == '0') {
                                String::new()
                            } else if i == 2 {
                                v[v.len().saturating_sub(2)..].to_string()
                            } else {
                                format!("{v:0>2}")
                            }
                        })
                        .collect();
                    check.compare(
                        &format!("sheet join -> {cell}"),
                        keys[0],
                        &parts.concat(),
                        &shown.replace(' ', ""),
                        Kind::Text,
                    );
                }
                "tin" => {
                    let off: String = keys.iter().map(|k| get(k)).collect();
                    check.compare(
                        &format!("sheet join -> {cell}"),
                        keys[0],
                        &off,
                        &shown,
                        Kind::Tin,
                    );
                }
                "branch" => {
                    let off = get(keys[0]).trim();
                    let off = if !off.is_empty() && off.len() < 5 {
                        format!("{off:0>5}")
                    } else {
                        off.to_string()
                    };
                    check.compare(
                        &format!("sheet join -> {cell}"),
                        keys[0],
                        &off,
                        &shown,
                        Kind::Text,
                    );
                }
                _ => {
                    let off = get(keys[0]);
                    check.compare(
                        &format!("sheet join -> {cell}"),
                        keys[0],
                        off,
                        &shown,
                        Kind::Text,
                    );
                }
            }
        }

        // 8. The rows a table grew: each of their cells prints the upload's
        //    value for its key, a centavo cell with the peso cell of its row.
        let mut cent_of: BTreeMap<String, String> = BTreeMap::new();
        for row in rows("money_joins") {
            cent_of.extend(pesos_and_cents(&row));
        }
        let cents: BTreeSet<&String> = cent_of.values().collect();
        // The part of its MM/DD/YYYY each cell of a date prints.
        let mut date_part: BTreeMap<String, usize> = BTreeMap::new();
        for row in rows("date_joins") {
            for (part, id) in ["mm_html_id", "dd_html_id", "yyyy_html_id"]
                .iter()
                .enumerate()
            {
                date_part.extend(text(&row, id).map(|cell| (cell, part)));
            }
        }
        for (cell, key) in &printed.grown {
            let own = own_id(cell);
            let row = &cell[own.len()..];
            // The header of a page carried on repeats its own page's keys.
            let key = key.split('@').next().unwrap_or(key);
            covered.insert(key.to_string());
            if cents.contains(&own.to_string()) {
                continue;
            }
            // The page's TIN and dates take several cells: each repeats the
            // cell of the form's own page.
            if row.starts_with('@') && (key.starts_with("derived:") || date_part.contains_key(own))
            {
                let (off, shown) = (printed.cell(own), printed.cell(cell));
                check.compare(
                    &format!("page header -> {cell}"),
                    key,
                    &off,
                    &shown,
                    Kind::Text,
                );
                continue;
            }
            let shown = match cent_of.get(own) {
                Some(cent) => {
                    let (peso, cent) = (printed.cell(cell), printed.cell(&format!("{cent}{row}")));
                    if cent.trim().is_empty() {
                        peso
                    } else {
                        format!("{}.{}", peso.trim(), cent.trim())
                    }
                }
                None => printed.cell(cell),
            };
            // A table's own subtotal of its added rows is no value of the
            // upload: `grow_tests.rs` of bir-sheet adds it up.
            if key.starts_with("grow:subtotal:") {
                assert!(!shown.trim().is_empty(), "{stem} {cell} prints no subtotal");
                continue;
            }
            let off = if key.starts_with("derived:") {
                map.get(key).map(String::as_str).unwrap_or("")
            } else {
                get(key)
            };
            if let Some(part) = date_part.get(own) {
                let off = off.split('/').nth(*part).unwrap_or("");
                check.compare(
                    &format!("grown date -> {cell}"),
                    key,
                    off,
                    &shown,
                    Kind::Amount,
                );
                continue;
            }
            let kind = if norm_numeric(off).is_some() {
                Kind::Amount
            } else {
                kind_of(key, off, &amounts)
            };
            check.compare(&format!("grown row -> {cell}"), key, off, &shown, kind);
        }

        // The smallest type such an amount prints in.
        for (size, _) in &printed.sized_amounts {
            let entry = smallest.entry(slug).or_insert((*size, stem.to_string()));
            if *size < entry.0 {
                *entry = (*size, stem.to_string());
            }
        }
        checked += check.checked;
        failures.extend(check.failures);
    }
    // The smallest type any such amount prints in, per sheet, over the
    // samples. A change that shrinks an amount further fails here.
    for (slug, (size, stem)) in &smallest {
        if dump {
            println!("smallest amount {slug}: {size} pt ({stem})");
        }
        let named = SMALLEST_AMOUNT_PT
            .iter()
            .find(|(sheet, _)| sheet == slug)
            .map(|(_, pt)| *pt);
        match named {
            Some(pt) if *size + 0.005 >= pt => {}
            _ => failures.push(format!(
                "{slug}: an amount prints at {size} pt ({stem}); SMALLEST_AMOUNT_PT names {named:?}"
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "print parity: {} mismatches in {} checks over {} samples:\n{}",
        failures.len(),
        checked,
        samples.len(),
        failures.join("\n")
    );
}

/// The joins of 1800 and 1801 that make one text of several keys, or of one
/// typed over the boxes: `(sheet, cell, upload keys, how)`.
const DONOR_ESTATE: &[(&str, &str, &[&str], &str)] = &[
    (
        "1801-2018",
        "p1c4",
        &[
            "frm1801v2018:txtDateMonth",
            "frm1801v2018:txtDateDay",
            "frm1801v2018:txtDateYear",
        ],
        "date",
    ),
    (
        "1801-2018",
        "p1c31",
        &[
            "frm1801v2018:txtTINE1",
            "frm1801v2018:txtTINE2",
            "frm1801v2018:txtTINE3",
        ],
        "tin",
    ),
    (
        "1801-2018",
        "p1c32",
        &["frm1801v2018:txtBranchCodeE"],
        "branch",
    ),
    (
        "1801-2018",
        "p1c33",
        &["frm1801v2018:telephoneNumber"],
        "text",
    ),
    ("1801-2018", "p1c38", &["frm1801v2018:treatyY"], "text"),
    ("1801-2018", "p1c50", &["frm1801v2018:freq_Mon"], "tick"),
    ("1801-2018", "p1c53", &["frm1801v2018:freq_Qtr"], "tick"),
    ("1801-2018", "p1c51", &["frm1801v2018:freq_Semi"], "tick"),
    ("1801-2018", "p1c52", &["frm1801v2018:freq_Other"], "tick"),
    (
        "1801-2018",
        "p1c197",
        &["frm1801v2018:freqOtherInput"],
        "text",
    ),
    (
        "1801-2018",
        "p1c201",
        &["frm1801v2018:txtInstallmentYear"],
        "text",
    ),
    ("1800-2018", "p1c26", &["frm1800v2018:txtZipCode"], "text"),
    ("1800-2018", "p1c57", &["frm1800v2018:TaxTreaty"], "text"),
];

/// 1701Q-2025Q2's upload holds `txt42A=-1,000.51`, which the official page
/// shows; the sheet's Item 42 box is a whole-peso comb with no centavo boxes
/// (a `peso_joins` row, p2c34): the amount prints over the boxes, centavos
/// and all.
#[test]
fn form_1701q_item_42_prints_the_uploads_centavos() {
    use bir_core::forms::queueable::QueueableForm as _;
    let map = super::form_1701q::sample_1701q().print_field_map();
    let xml = std::fs::read_to_string(samples_dir().join("1701Q-2025Q2.official.xml"))
        .expect("official xml");
    let official = parse_official_xml_fields(&xml);
    assert_eq!(official["frm1701q:txt42A"], "-1,000.51");
    let data = bir_sheet::embedded_sheet("1701q-2018").expect("a committed sheet");
    let printed = Printed::of(&bir_sheet::fill_sheet(&data, &map).expect("the sheet fills"));
    assert!(
        printed
            .slots("p2c34")
            .iter()
            .all(|input| input.value.is_empty())
    );
    assert_eq!(printed.cell("p2c34"), "-1,000.51");
}

/// TINs and ATCs are identifiers: they print whole on the page, shrunk to
/// their cell, never shortened with "...".
#[test]
fn tins_and_atcs_print_whole_on_the_page() {
    let cases: [(&str, &str, &[(&str, &str)]); 4] = [
        (
            "1600PT-062025",
            "1600-pt-2018",
            &[("p2c16", "987654321000"), ("p2c23", "111222339000")],
        ),
        (
            "1600VT-062025",
            "1600-vt-2018",
            &[("p2c16", "987654321000"), ("p2c23", "111222339000")],
        ),
        (
            "2200P-03132025",
            "2200p-2020",
            &[("p2c376", "999"), ("p2c390", "998")],
        ),
        ("2200AN-06302025", "2200an-2018", &[("p2c245", "130")]),
    ];
    let samples = official_samples();
    for (stem, slug, cells) in cases {
        let map = &samples.iter().find(|(s, _)| *s == stem).expect(stem).1;
        let data = bir_sheet::embedded_sheet(slug).expect("a committed sheet");
        let printed = Printed::of(&bir_sheet::fill_sheet(&data, map).expect("the sheet fills"));
        for (cell, value) in cells {
            // A narrow column gives a TIN's branch code a line of its own.
            let shown = printed.cell(cell).replace('\n', "");
            assert_eq!(shown, *value, "{stem} {cell}");
        }
    }
}
