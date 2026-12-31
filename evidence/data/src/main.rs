//! data-proof write <db>   : the released version makes a database with made-up people
//! data-proof read <db> <out.json> : opens it as the app does and keeps what the app's own reads say
//! data-proof go-on <db>   : the newer version keeps working with it
use bir_core::db::Database;
use serde_json::{Value, json};
use std::collections::BTreeMap;
type R<T = ()> = Result<T, Box<dyn std::error::Error>>;
pub const HEAD: &str = "12345678900000";
pub const BRANCH: &str = "12345678900001";
pub const FIRM: &str = "98765432100000";
pub const SERVER: &str = "https://account.invalid";
pub const KEY: &str = "made-up-account";

#[cfg(feature = "write")]
mod writer;

fn text<T, E: std::fmt::Display>(r: Result<T, E>, f: impl FnOnce(T) -> Value) -> Value {
    match r { Ok(v) => f(v), Err(e) => json!({ "refused": e.to_string() }) }
}

fn reads(db: &Database) -> Value {
    let mut out = BTreeMap::new();
    let mut put = |k: String, v: Value| { out.insert(k, v); };
    put("taxpayers".into(), text(db.list_taxpayers(), |all| all.iter().map(|t| json!({
        "root": t.taxpayer.tin_root, "name": t.taxpayer.name, "type": t.taxpayer.taxpayer_type,
        "type_confirmed": t.taxpayer.taxpayer_type_confirmed, "born": t.taxpayer.birth_date, "archived": t.taxpayer.archived,
        "created": t.taxpayer.created_at, "updated": t.taxpayer.updated_at,
        "branches": t.branches.iter().map(|b| json!({ "tin": b.tin, "code": b.branch_code, "name": b.name, "head": b.is_head_office,
            "facts": b.facts.iter().map(|(k, v)| json!([k, v.value, v.inherited])).collect::<Vec<_>>() })).collect::<Vec<_>>() })).collect()));
    for tin in [HEAD, BRANCH, FIRM] {
        put(format!("{tin} profile"), text(db.get_profile(tin), |p| json!(p)));
        put(format!("{tin} years"), text(db.list_tax_years(tin), |y| json!(y)));
        put(format!("{tin} years with a list"), text(db.list_forms_set_years(tin), |y| json!(y)));
        for year in 2022..=2027u16 {
            put(format!("{tin} {year} forms"), text(db.get_per_year_forms(tin, year), |s| json!(s)));
            put(format!("{tin} {year} active forms"), text(db.active_form_codes_for_year(tin, year), |s| json!(s)));
            put(format!("{tin} {year} facts"), text(db.year_facts(tin, year), |f| json!(f)));
            put(format!("{tin} {year} facts page"), text(db.year_facts_view(tin, year), |f| json!(f)));
            put(format!("{tin} {year} election locked"), text(db.income_tax_election_locked(tin, year), |f| json!(f)));
            put(format!("{tin} {year} profile"), text(db.get_profile_for_year(tin, year), |p| json!(p)));
            put(format!("{tin} {year} returns"), text(db.list_draft_summaries(tin, year), |all| all.iter().map(|d| json!([d.id, d.form_code, d.quarter, d.month, d.status, d.updated_at])).collect()));
        }
        put(format!("{tin} returns"), text(db.list_draft_summaries_all_years(tin), |all| all.iter().map(|d| json!({
            "id": d.id, "form": d.form_code, "year": d.taxable_year, "quarter": d.quarter, "month": d.month, "status": d.status, "updated": d.updated_at,
            "content": text(db.draft_summary_and_json(d.id), |c| json!(c.map(|(_, j)| serde_json::from_str::<Value>(&j).unwrap_or(Value::String(j))))),
            "to pay": text(db.draft_amount_payable(d.id), |a| json!(a)) })).collect()));
        put(format!("{tin} templates"), text(db.list_form_templates(tin), |all| all.iter().map(|t| json!([t.id, t.form_code, t.fields, t.created_at, t.updated_at])).collect()));
        put(format!("{tin} old program's returns"), text(db.list_legacy_filed_returns_for_tin(tin), |all| all.iter().map(|l| json!([l.id, l.sha256, l.form_identity, l.form_id, l.period, l.amendment_version, l.email_copy, l.source_filename, l.raw_file, l.fields_json, l.imported_at])).collect()));
        put(format!("{tin} submissions"), text(db.list_submissions_for_tin(tin), |s| json!(s)));
        put(format!("{tin} confirmations of others"), text(db.list_unmatched_account_confirmations(SERVER, KEY), |s| json!(s.len())));
    }
    put("queued".into(), text(db.list_all_queued_submissions(), |a| a.iter().map(|d| json!(d.id)).collect()));
    put("filed".into(), text(db.list_all_filed_submissions(), |a| a.iter().map(|d| json!(d.id)).collect()));
    put("queued count".into(), text(db.count_queued_drafts(), |a| json!(a)));
    put("in flight".into(), text(db.count_drafts_in_flight(), |a| json!(a)));
    put("receipts".into(), (1..6i64).map(|id| text(db.get_submission_receipt_by_id(id), |r| json!(r))).collect());
    put("settings".into(), text(db.settings_with_prefix(""), |s| json!(s)));
    put("jobs".into(), text(db.list_jobs(), |s| json!(s)));
    put("alerts".into(), text(db.list_active_alerts(None), |s| json!(s)));
    put("mail".into(), text(db.account_mail(SERVER, KEY), |m| json!([m.on, m.boxes, m.walked, m.walking, m.checked_at])));
    put("setups".into(), text(db.list_setups(&bir_core::profile::TaxpayerType::Individual), |s| json!(s)));
    json!(out)
}

#[cfg(feature = "newer")]
fn only_newer(db: &Database) -> R<Value> {
    let mut all = vec![];
    for tin in [HEAD, BRANCH, FIRM] {
        for d in db.list_draft_summaries_all_years(tin)? {
            all.push(json!({ "id": d.id, "form": d.form_code, "status": d.status, "has a name": db.return_id(d.id)?.is_some(),
                "paid mark": db.paid_mark(d.id)?.is_some(), "filed elsewhere": db.is_filed_elsewhere(d.id)?, "by another account": db.is_filed_by_another_account(d.id)? }));
        }
    }
    Ok(json!(all))
}

#[cfg(feature = "newer")]
fn go_on(path: &str) -> R {
    let db = Database::open(path)?;
    let queued = db.get_2551q_draft(HEAD, 2026, 1)?.ok_or("no queued return")?;
    db.cancel_queued_2551q_submission(&queued)?;
    let mut back = db.get_2551q_draft(HEAD, 2026, 1)?.ok_or("gone")?;
    println!("  taken out of the queue: status {:?}", back.status);
    back.schedule_1[0].taxable_amount = 222_000.0;
    back.recompute(None);
    db.save_2551q_draft(&back)?;
    println!("  changed and saved: tax {}", db.get_2551q_draft(HEAD, 2026, 1)?.ok_or("gone")?.total_tax_due);
    println!("  year 2027 added: {:?}", db.add_tax_year(HEAD, 2027, true)?.forms);
    let facts = bir_core::tax_profile::YearFactsPatch::from_json(&json!({ "income_tax_election": "EightPercent" }))?;
    println!("  election of 2027 set: {:?}", db.set_year_facts(HEAD, 2027, &facts)?.facts.income_tax_election);
    println!("  election of 2025, a filed year, to 8%: {}", match db.set_year_facts(HEAD, 2025, &facts) { Ok(_) => "ACCEPTED".into(), Err(e) => format!("refused, {e}") });
    db.close()?;
    Ok(())
}

fn main() -> R {
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        #[cfg(feature = "write")]
        "write" => writer::write(&a[2]),
        "read" => {
            let (db, moved_away) = Database::open_or_recreate(&a[2])?;
            if moved_away.is_some() { return Err("the database was moved away as damaged".into()); }
            #[allow(unused_mut)]
            let mut v = json!({ "same": reads(&db) });
            #[cfg(feature = "newer")]
            { v["newer"] = only_newer(&db)?; }
            db.close()?;
            std::fs::write(&a[3], serde_json::to_string_pretty(&v)?)?;
            Ok(())
        }
        #[cfg(feature = "newer")]
        "go-on" => go_on(&a[2]),
        other => Err(format!("no {other} in this build").into()),
    }
}
