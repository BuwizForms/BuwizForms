//! print_all <out> [cases]: every form blank, every sample return, a few returns made here, and every case
//! (`{"slug": .., "fields": {..}}`), each as a PDF.
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bir_core::forms::form_1701ms::Form1701MsDraft;
use bir_core::forms::form_1702mx::Form1702MXDraft;
use bir_core::forms::form_1702rt::Form1702RTDraft;
use bir_core::forms::form_2550m::{Form2550MAllocation, Form2550MDraft, Form2550MTaxRelief};
use bir_core::forms::form_2550q::Form2550QDraft;
use bir_core::forms::queueable::QueueableForm;
use bir_sheet_test_fixtures::{continuation_samples, dummy_profile, print_map_samples};

type Fields = BTreeMap<String, String>;

fn print(slug: &str, fields: &Fields, to: &Path) -> Result<usize, String> {
    let sheet = bir_sheet::embedded_sheet(slug).map_err(|e| format!("{slug}: {e}"))?;
    let filled = bir_sheet::fill_sheet(&sheet, fields).map_err(|e| format!("{slug}: {e}"))?;
    // The boxes to press of a form with added rows: page, cell, key, place in form points, the page's transform.
    let of_form = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .enumerate();
    let boxes: Vec<serde_json::Value> = of_form
        .flat_map(|(page, form)| {
            form.cells
                .iter()
                .map(move |cell| (page, form.transform, &cell.cell))
        })
        .filter(|(_, _, cell)| cell.fillable() && !cell.writer_key.is_empty())
        .map(|(page, transform, cell)| {
            let at = cell.hit_box();
            serde_json::json!([
                page,
                cell.id,
                cell.writer_key,
                at.x,
                at.y,
                at.w,
                at.h,
                transform
            ])
        })
        .collect();
    if boxes
        .iter()
        .any(|one| one[1].as_str().is_some_and(|id| id.contains('+')))
    {
        let text = serde_json::to_string(&boxes).map_err(|e| e.to_string())?;
        fs::write(to.with_extension("boxes.json"), text)
            .map_err(|e| format!("{}: {e}", to.display()))?;
    }
    let pages = bir_sheet::layout(&filled).map_err(|e| format!("{slug}: {e}"))?;
    let pdf = bir_sheet::pdf::write_pdf(&pages, &mut bir_sheet::pdf::Fonts::default())
        .map_err(|e| format!("{slug}: {e}"))?;
    fs::write(to, pdf).map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(pages.len())
}

fn drafts() -> Vec<(&'static str, &'static str, Fields)> {
    let mut out = Vec::new();
    let non = |code: &str| dummy_profile(code, "Corporation");
    let person = |code: &str| dummy_profile(code, "Individual");

    for (name, exempt, direct, shared) in [
        ("2550q-schedule-2", 8_888.0, 20_000.0, 1_111.0),
        (
            "2550q-schedule-2-large",
            123_456_789_012.34,
            987_654_321.09,
            345_678_901_234.56,
        ),
    ] {
        let mut draft = Form2550QDraft::new_from_profile(&non("2550Q"), 2025, 2);
        draft.part_iv.item_31a_vatable_sales = Some(100_000.0);
        draft.part_iv.item_33a_exempt_sales = Some(exempt);
        draft
            .schedule_2
            .input_tax_directly_attributable_to_exempt_sales = Some(direct);
        draft.schedule_2.input_tax_not_directly_attributable = Some(shared);
        draft.recompute();
        out.push((name, "2550q-2024", draft.print_field_map()));
    }

    let shared = |not_direct_input_tax| Form2550MAllocation {
        direct_input_tax: 1_000.0,
        not_direct_input_tax,
    };
    for (name, relief, codes, amounts) in [
        (
            "2550m-july-2020",
            Form2550MTaxRelief::InternationalTaxTreaty,
            &["VB010", "VC010", "VT010"][..],
            [1_200.0, 300.0],
        ),
        (
            "2550m-long-names",
            Form2550MTaxRelief::SpecialRate,
            &["VS062", "VB106", "VB101", "VB105", "VB111", "VP102"][..],
            [123_456_789_012.34, 98_765_432_101.23],
        ),
    ] {
        let mut draft = Form2550MDraft::new_from_profile(&non("2550M"), 2020, 7);
        draft.tax_relief = relief;
        for (n, code) in codes.iter().enumerate() {
            if let Err(error) = draft.add_sales_atc(code) {
                eprintln!("2550M {code}: {error}");
                continue;
            }
            if let Some(row) = draft.sales_schedule.last_mut() {
                row.amount = 10_000.0 * (n + 1) as f64;
            }
        }
        draft.sales_to_government = 250_000.0;
        draft.exempt_sales = 12_345.67;
        draft.schedule_4 = Some(shared(amounts[0]));
        draft.schedule_5 = Some(shared(amounts[1]));
        draft.recompute();
        out.push((name, "2550m-2007", draft.print_field_map()));
    }

    for (name, signs, number) in [
        ("1701ms-items-33-34", "Juana Santos", "123-456-789-00000"),
        (
            "1701ms-item-34-letters",
            "Maria Clara Dela Cruz-Santos de los Reyes III",
            "123 456 789 (PRC 0012345)",
        ),
    ] {
        let mut draft = Form1701MsDraft::new_from_profile(&person("1701MS"), 2025);
        draft.signatory_name = signs.into();
        draft.authorized_representative = number.into();
        out.push((name, "1701ms-2024", draft.print_field_map()));
    }

    for (name, code) in [
        ("1702rt-other-code", "IC020"),
        ("1702rt-longest-name", "IC070"),
    ] {
        let mut draft = Form1702RTDraft::new_from_profile(&non("1702RT"), 2025, 12);
        draft.atc.other_selected = true;
        draft.atc.other_code = code.into();
        out.push((name, "1702rt-2018c", draft.print_field_map()));
    }
    for (name, code) in [
        ("1702mx-other-code", "IC030"),
        ("1702mx-hospitals", "IC031"),
    ] {
        let mut draft = Form1702MXDraft::new_from_profile(&non("1702MX"), 2025);
        draft.atc.other_selected = true;
        draft.atc.other_code = code.into();
        out.push((name, "1702mx-2018c", draft.print_field_map()));
    }
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let folder = |name: &str| -> Result<PathBuf, std::io::Error> {
        let path = args[0].join(name);
        fs::create_dir_all(&path)?;
        Ok(path)
    };
    let (blank, filled, samples) = (folder("blank")?, folder("filled")?, folder("samples")?);
    let mut jobs: Vec<(String, Fields, PathBuf)> = Vec::new();
    for slug in bir_sheet::embedded_slugs() {
        jobs.push((
            slug.to_string(),
            Fields::new(),
            blank.join(format!("{slug}.pdf")),
        ));
    }
    for sample in continuation_samples() {
        let to = samples.join(format!("{}--{}.pdf", sample.slug, sample.sample));
        jobs.push((sample.slug.to_string(), sample.fields, to));
    }
    let plain = folder("print-map")?;
    for sample in print_map_samples() {
        let to = plain.join(format!("{}--{}.pdf", sample.slug, sample.sample));
        jobs.push((sample.slug.to_string(), sample.fields, to));
    }
    for (name, slug, fields) in drafts() {
        jobs.push((slug.to_string(), fields, filled.join(format!("{name}.pdf"))));
    }
    if let Some(cases) = args.get(1) {
        for entry in fs::read_dir(cases)? {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let case: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
            let slug = case["slug"]
                .as_str()
                .ok_or("a case without a slug")?
                .to_string();
            let fields = serde_json::from_value(case["fields"].clone())?;
            let stem = path
                .file_stem()
                .ok_or("a case without a name")?
                .to_string_lossy()
                .into_owned();
            jobs.push((slug, fields, filled.join(format!("case-{stem}.pdf"))));
        }
    }
    let (jobs, failures) = (Mutex::new(jobs), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let Some((slug, fields, to)) = jobs.lock().unwrap().pop() else {
                        break;
                    };
                    match print(&slug, &fields, &to) {
                        Ok(pages) => println!("{} {pages} pages", to.display()),
                        Err(error) => failures
                            .lock()
                            .unwrap()
                            .push(format!("{}: {error}", to.display())),
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n").into())
    }
}
