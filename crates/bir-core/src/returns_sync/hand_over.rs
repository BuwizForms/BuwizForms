//! What was filed from here for the owner of a TIN shared with this account
//! goes to the owner, who keeps returns online. Whether this account keeps its
//! own does not matter. The server says which filings wait, and only for a
//! TIN that is shared for filing is it asked at all.

use std::collections::{HashMap, HashSet};

use bir_submit::{ReturnsError, TinKey, tins::ShareRole};

use super::{End, PAGES, ReturnsCheck};
use crate::db::SentReturn;
use crate::filings::tin_digits;

impl ReturnsCheck<'_> {
    pub(super) async fn hand_over(&self) -> Result<(), End> {
        let sent = self.with(|db| db.sent_returns_not_asked())?;
        if sent.is_empty() {
            return Ok(());
        }
        let Ok(tins) = self.server.account_tins(60).await else {
            return Err(End::Now);
        };
        let shared: HashSet<String> = (tins.rows.iter())
            .filter(|row| (row.shared.as_ref()).is_some_and(|share| share.role == ShareRole::File))
            .map(|row| tin_digits(&row.key))
            .collect();
        let mut of_ticket: HashMap<String, &SentReturn> = HashMap::new();
        for one in &sent {
            let tin = TinKey::parse(&one.tin).map(|key| tin_digits(&key));
            if tin.is_some_and(|tin| shared.contains(&tin))
                && let Some(whole) = self.with(|db| db.sent_return(one))?
            {
                of_ticket.insert(whole.ticket, one);
            }
        }
        if !of_ticket.is_empty() {
            self.give(&of_ticket).await?;
        }
        self.with(|db| db.asked_to_hand_over(&sent))
    }

    async fn give(&self, of_ticket: &HashMap<String, &SentReturn>) -> Result<(), End> {
        let mut next: Option<String> = None;
        for _ in 0..PAGES {
            let page = match self.server.filings_to_hand_over(next.as_deref()).await {
                Ok(page) => page,
                Err(ReturnsError::NotFound) => return Ok(()),
                Err(error) => return Err(later(&error)),
            };
            for filing in page.filings {
                let Some(sent) = of_ticket.get(&filing.ticket) else {
                    continue;
                };
                let Some(whole) = self.with(|db| db.sent_return(sent))? else {
                    continue;
                };
                match self
                    .server
                    .hand_filing_over(&filing.id, &whole.content)
                    .await
                {
                    Ok(()) => {}
                    Err(
                        error @ (ReturnsError::NotTaken(_)
                        | ReturnsError::NotFound
                        | ReturnsError::TooLarge
                        | ReturnsError::Refused { .. }),
                    ) => tracing::info!("the owner does not get a filed return: {error}"),
                    Err(error) => return Err(later(&error)),
                }
            }
            if !page.more || page.next == next {
                break;
            }
            next = page.next;
        }
        Ok(())
    }
}

/// The next check asks again.
fn later(error: &ReturnsError) -> End {
    let text = crate::logging::redact_external_text_for_log(&error.to_string());
    tracing::info!("filed returns were not handed over: {text}");
    End::Now
}
