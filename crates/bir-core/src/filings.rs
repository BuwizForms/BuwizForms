//! The filing record as this app uses it: which of the account's filings a
//! return here stands beside, and whether the person already said to send it.

use bir_submit::client::FileName;
use bir_submit::{FiledBy, FilingState, ReturnMark, TinKey};

/// A return as the filing record names it: the form without its version, and
/// the period without the clock and the version number a file name may add.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ReturnName {
    /// Fourteen digits.
    pub tin: String,
    pub form: String,
    pub period: String,
}

impl std::fmt::Debug for ReturnName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReturnName")
            .field("form", &self.form)
            .finish_non_exhaustive()
    }
}

/// The forms whose file name says after the period when the return was made.
const WITH_CLOCK: [&str; 2] = ["0605", "2200S"];

impl ReturnName {
    pub fn of_file(filename: &str) -> Option<Self> {
        let name = FileName::parse(crate::transport::iaf_basename(filename))?;
        let form = without_version(&name.form);
        let period = without_amendment(&name.period);
        let period = match WITH_CLOCK.contains(&form) {
            true => period.get(..8)?,
            false => period,
        };
        Some(Self {
            tin: tin_digits(&TinKey::parse(&name.tin)?),
            form: form.to_owned(),
            period: period.to_owned(),
        })
    }
}

pub(crate) fn tin_digits(key: &TinKey) -> String {
    format!("{}{}", key.root(), key.branch())
}

/// `1701Q` of `1701Qv2018`, `1702RT` of `1702RTv2018C`.
pub(crate) fn without_version(form: &str) -> &str {
    match form.split_once('v') {
        Some((family, version))
            if version.len() >= 4 && version.bytes().take(4).all(|byte| byte.is_ascii_digit()) =>
        {
            family
        }
        _ => form,
    }
}

/// `2026Q1` of `2026Q1V2`.
pub(crate) fn without_amendment(period: &str) -> &str {
    match period.rsplit_once('V') {
        Some((own, number))
            if !own.is_empty()
                && (1..=2).contains(&number.len())
                && number.bytes().all(|byte| byte.is_ascii_digit())
                && !number.starts_with('0') =>
        {
            own
        }
        _ => period,
    }
}

/// Why a return waits for the person: Buwiz has it on record.
#[derive(Clone, PartialEq, Eq)]
pub struct FilingStop {
    /// The server's sentence with its code in brackets.
    pub reason: String,
    /// The person said to send it all the same.
    pub known: bool,
}

impl std::fmt::Debug for FilingStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilingStop")
            .field("code", &bir_submit::wire::on_record_code(&self.reason))
            .field("known", &self.known)
            .finish()
    }
}

/// What the worker does with a queued return before its send.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BeforeSend {
    Send(ReturnMark),
    /// Back to Draft with this reason: the person has not answered yet.
    Ask(String),
}

pub(crate) fn before_send(stop: Option<FilingStop>, amended: Option<bool>) -> BeforeSend {
    match stop {
        // Buwiz asks nothing about an amended return.
        Some(stop) if !stop.known && amended != Some(true) => BeforeSend::Ask(stop.reason),
        stop => BeforeSend::Send(ReturnMark {
            amended,
            known: stop.is_some_and(|stop| stop.known),
        }),
    }
}

/// What the person is asked before a return is queued that is on record as
/// `state`; `None` when nothing stands in its way.
pub fn question(state: FilingState, by: FiledBy) -> Option<String> {
    let who = match by {
        FiledBy::You => "from your account",
        FiledBy::Owner => "by the owner of this TIN",
        FiledBy::AnotherAccount => "by another account",
    };
    Some(match state {
        FilingState::Filed | FilingState::Confirmed => format!(
            "This return was already filed {who}. To correct it, mark this one as amended. Continue only if both are right."
        ),
        FilingState::MaybeFiled => format!(
            "This return may have been filed {who}: that send broke off. Look for the BIR's confirmation email first. Continue only if it never arrived."
        ),
        FilingState::BeingFiled => format!(
            "This return is being filed {who} now. Wait a few minutes to see how that ends. Continue only if both are right."
        ),
        FilingState::Unknown => {
            "Buwiz has this return on record, in a way this app does not know. Check with the BIR whether it was filed before you continue.".to_owned()
        }
        FilingState::NotFiled => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(file: &str) -> (String, String, String) {
        let name = ReturnName::of_file(file).unwrap();
        (name.tin, name.form, name.period)
    }

    #[test]
    fn a_file_is_named_as_the_record_names_it() {
        for (form, period, family, kept) in [
            ("1701Qv2018", "2026Q1", "1701Q", "2026Q1"),
            ("1701Qv2018", "2026Q1V12", "1701Q", "2026Q1"),
            ("1702RTv2018C", "122025", "1702RT", "122025"),
            ("0605", "12312025090203", "0605", "12312025"),
            ("2200S", "06302025015404V2", "2200S", "06302025"),
            ("0619F", "062025WB", "0619F", "062025WB"),
            ("1606", "06152025_T123456", "1606", "06152025_T123456"),
            ("1606", "06152025_V", "1606", "06152025_V"),
            ("1604C", "2025", "1604C", "2025"),
        ] {
            let file = format!("000222336000-{form}-{period}#a@example.com#.xml");
            let expected = ("00022233600000".into(), family.to_owned(), kept.to_owned());
            assert_eq!(named(&file), expected, "{form} {period}");
        }
        assert!(ReturnName::of_file("notes.txt").is_none());
    }

    #[test]
    fn a_stop_waits_for_the_person_and_then_says_so() {
        let stop = |known| FilingStop {
            reason: "It was filed. (already_filed)".into(),
            known,
        };
        assert_eq!(
            before_send(Some(stop(false)), Some(false)),
            BeforeSend::Ask("It was filed. (already_filed)".into())
        );
        for (stop, known) in [
            (None, false),
            (Some(stop(true)), true),
            (Some(stop(false)), false),
        ] {
            let mark = ReturnMark {
                amended: Some(true),
                known,
            };
            assert_eq!(before_send(stop, Some(true)), BeforeSend::Send(mark));
        }
    }
}
