//! The print-zero-default key catalog derived from committed sheet data.

use std::collections::BTreeMap;

use crate::SheetData;

fn is_text_only_caption(caption: &str) -> bool {
    (caption.contains("legal basis")
        || caption.contains("registered activity")
        || caption.contains("description")
        || caption.contains("specify"))
        && !caption.contains("amount")
        && !caption.contains("tax")
        && !caption.contains("rate")
        && !caption.contains("number")
        && !caption.contains("no.")
}

/// The printed writer keys of one loaded sheet, paired with whether their
/// printed captions describe non-numeric text boxes.
pub fn printed_writer_keys_for(data: &SheetData) -> BTreeMap<String, bool> {
    let mut keys = BTreeMap::new();
    for join in &data.writer_cells.joins {
        let caption = join
            .printed
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        keys.insert(join.writer_key.clone(), is_text_only_caption(&caption));
    }
    for join in &data.writer_cells.derived_joins {
        // key/line/concat entries and a rate's whole and tenths parts
        // correspond to joins in the HTML writer; short-date/tick operations
        // were xbox or special fills there, not text joins.
        if !matches!(
            join.op,
            crate::derived::DerivedJoinOp::Line { .. }
                | crate::derived::DerivedJoinOp::Concat { .. }
                | crate::derived::DerivedJoinOp::Key { .. }
                | crate::derived::DerivedJoinOp::Whole { .. }
                | crate::derived::DerivedJoinOp::Tenths { .. }
        ) {
            continue;
        }
        let caption = join
            .printed
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        keys.insert(join.writer_key.clone(), is_text_only_caption(&caption));
    }
    for join in &data.writer_cells.money_joins {
        keys.insert(join.writer_key.clone(), false);
    }
    keys
}

/// Every official writer key mapped to a printed text or money box on `slug`.
/// An unknown or invalid committed slug answers an empty map.
pub fn printed_writer_keys(slug: &str) -> BTreeMap<String, bool> {
    crate::embedded_sheet(slug)
        .map(|data| printed_writer_keys_for(&data))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tests/printed-keys.tsv`: each form, how many keys it prints a text or
    /// an amount for, and those whose box holds words. After a change made on
    /// purpose, run it once with `BIR_SHEET_PRINTED_KEYS_UPDATE=1` and read the
    /// diff.
    #[test]
    fn every_form_prints_its_listed_keys() {
        let mut list = String::new();
        for slug in crate::embedded_slugs() {
            let keys = printed_writer_keys(slug);
            let words: Vec<&str> = (keys.iter())
                .filter(|(_, words)| **words)
                .map(|(key, _)| key.as_str())
                .collect();
            list.push_str(&format!("{slug}\t{}\t{}\n", keys.len(), words.join(" ")));
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/printed-keys.tsv");
        if std::env::var_os("BIR_SHEET_PRINTED_KEYS_UPDATE").is_some() {
            std::fs::write(path, &list).unwrap();
        }
        let expected = std::fs::read_to_string(path).expect("tests/printed-keys.tsv");
        for (printed, listed) in list.lines().zip(expected.lines()) {
            assert_eq!(printed, listed);
        }
        assert_eq!(list.len(), expected.len(), "printed-keys.tsv lines");
    }
}
