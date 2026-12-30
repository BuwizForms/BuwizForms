//! The returns kept online, after each check for Mail and soon after a return
//! changed here.

use super::mail::Check;
use crate::db::AccountScope;
use crate::returns_sync::ReturnsCheck;

impl Check<'_> {
    pub(super) async fn returns_both_ways(&self) {
        let Some(server) = self.reader.returns() else {
            return;
        };
        let check = ReturnsCheck {
            server,
            scope: AccountScope {
                server_url: self.server_url,
                account_key: self.account_key,
            },
            db: self.db,
            live: &|| !self.signed_out(),
        };
        match check.run().await {
            Ok(true) => crate::ipc::post_db_changed(),
            Ok(false) => {}
            Err(error) => tracing::warn!("the returns online could not be kept: {error}"),
        }
    }
}
