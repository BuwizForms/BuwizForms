//! The committed sheets (`sheets/<slug>.json`) read as data for the tests that
//! hold the page against the paper: which box each writer key prints in with its
//! printed caption (`writer_cells`), the printed words, and where the cells are.

use std::collections::BTreeMap;

use serde_json::Value;

#[derive(serde::Deserialize)]
struct Sheet {
    papers: Vec<Paper>,
    writer_cells: Value,
}

#[derive(serde::Deserialize)]
struct Paper {
    pages: Vec<SheetPage>,
}

#[derive(serde::Deserialize)]
struct SheetPage {
    captions: Vec<Caption>,
    cells: Vec<Cell>,
}

#[derive(serde::Deserialize)]
struct Caption {
    text: String,
}

/// One cell of a sheet: its left edge and width in points, and its comb boxes.
#[derive(serde::Deserialize)]
pub(super) struct Cell {
    id: String,
    pub(super) x: f64,
    pub(super) w: f64,
    comb_slots: Vec<serde::de::IgnoredAny>,
}

fn sheet(slug: &str) -> Sheet {
    let path = format!("{}/../../sheets/{slug}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("a committed sheet");
    serde_json::from_str(&text).expect("sheet json")
}

fn pages(slug: &str) -> impl Iterator<Item = SheetPage> {
    sheet(slug).papers.into_iter().flat_map(|paper| paper.pages)
}

/// The sheet's printed words in reading order, one space between them, with
/// typographic apostrophes read as plain ones.
pub(super) fn sheet_text(slug: &str) -> String {
    let runs: Vec<String> = pages(slug)
        .flat_map(|page| page.captions)
        .map(|caption| caption.text.replace('\u{2019}', "'"))
        .collect();
    (runs.iter().flat_map(|run| run.split_whitespace()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cell `id` of a sheet.
pub(super) fn sheet_cell(slug: &str, id: &str) -> Cell {
    (pages(slug).flat_map(|page| page.cells))
        .find(|cell| cell.id == id)
        .expect("a cell of the sheet")
}

/// The boxes of each comb cell of a sheet.
pub(super) fn comb_slots(slug: &str) -> BTreeMap<String, usize> {
    (pages(slug).flat_map(|page| page.cells))
        .filter(|cell| !cell.comb_slots.is_empty())
        .map(|cell| (cell.id, cell.comb_slots.len()))
        .collect()
}

/// The sheet of a return as the app prints it, filled with the print map's values.
pub(super) fn paper(slug: &str, fields: &BTreeMap<String, String>) -> bir_sheet::FilledSheet {
    let sheet = bir_sheet::embedded_sheet(slug).expect("a committed sheet");
    bir_sheet::fill_sheet(&sheet, fields).unwrap_or_else(|error| panic!("{slug} prints: {error}"))
}

/// What the paper shows in cell `id`: the characters of its boxes in order, or the
/// lines of a text laid over them. Pesos and centavos of one cell have a point between them.
pub(super) fn on_paper(paper: &bir_sheet::FilledSheet, id: &str) -> String {
    on_paper_sized(paper, id).0
}

/// [`on_paper`], and the type size of a text laid over the cell's boxes.
pub(super) fn on_paper_sized(paper: &bir_sheet::FilledSheet, id: &str) -> (String, Option<f64>) {
    let cell = cells_of(paper)
        .find(|cell| cell.cell.id == id)
        .unwrap_or_else(|| panic!("{} has cell {id}", paper.slug));
    shown(cell)
}

/// What the comb cells of the paper show, page by page in the sheet's order.
pub(super) fn combs_on_paper(paper: &bir_sheet::FilledSheet) -> Vec<String> {
    cells_of(paper)
        .filter(|cell| !cell.cell.comb_slots.is_empty())
        .map(|cell| shown(cell).0)
        .collect()
}

/// What the paper shows in the box that carries writer key `name` itself.
pub(super) fn on_paper_named(paper: &bir_sheet::FilledSheet, name: &str) -> String {
    let carries = |cell: &&bir_sheet::FilledCell| {
        let slots = (cell.cell.comb_slots.iter()).filter_map(|slot| slot.input.as_ref());
        (cell.cell.inputs.iter().chain(slots)).any(|input| input.name == name)
    };
    let cell = cells_of(paper).find(carries);
    shown(cell.unwrap_or_else(|| panic!("{} has a box named {name}", paper.slug))).0
}

fn cells_of(paper: &bir_sheet::FilledSheet) -> impl Iterator<Item = &bir_sheet::FilledCell> {
    (paper.papers.iter().flat_map(|sheet| &sheet.pages)).flat_map(|page| &page.cells)
}

fn shown(cell: &bir_sheet::FilledCell) -> (String, Option<f64>) {
    let mut runs: Vec<_> = cell.runs.iter().collect();
    runs.sort_by(|a, b| {
        let place = |run: &bir_sheet::FilledTextRun| {
            (run.slot_index.unwrap_or(u32::MAX), run.text.y, run.text.x)
        };
        (place(a).partial_cmp(&place(b))).expect("a place on the paper")
    });
    let part = |end: &str| {
        (runs.iter())
            .find(|run| run.input_id.as_deref().is_some_and(|id| id.ends_with(end)))
            .map(|run| run.text.text.as_str())
    };
    if let (Some(pesos), Some(centavos)) = (part("-peso"), part("-cents")) {
        return (format!("{pesos}.{centavos}"), None);
    }
    let over = (runs.iter()).find(|run| run.slot_index.is_none() && !run.text.text.is_empty());
    let size = over
        .filter(|_| !cell.cell.comb_slots.is_empty())
        .map(|run| run.text.size);
    let between = if runs.iter().any(|run| run.input_id.is_none()) {
        "\n"
    } else {
        ""
    };
    let text = (runs.iter().map(|run| run.text.text.as_str()))
        .collect::<Vec<_>>()
        .join(between);
    (text, size)
}

/// The sheet's join lists. Each join also has `html_id` (or `peso_html_id` and
/// `cent_html_id`), the first cell it prints in, and a `not_joined` entry of one
/// key has it as `writer_key`.
pub(super) fn writer_cells(slug: &str) -> Value {
    let mut writer_cells = sheet(slug).writer_cells;
    for list in ["joins", "xbox_joins", "peso_joins"] {
        for join in writer_cells[list].as_array_mut().into_iter().flatten() {
            join["html_id"] = join["html_ids"][0].clone();
        }
    }
    for join in (writer_cells["money_joins"].as_array_mut().into_iter()).flatten() {
        for part in ["peso_html_id", "cent_html_id"] {
            join[part] = join["cells"][0][part].clone();
        }
    }
    for entry in (writer_cells["not_joined"].as_array_mut().into_iter()).flatten() {
        if entry["writer_keys"]
            .as_array()
            .is_some_and(|keys| keys.len() == 1)
        {
            entry["writer_key"] = entry["writer_keys"][0].clone();
        }
    }
    writer_cells
}
