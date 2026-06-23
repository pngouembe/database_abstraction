//! The [`AccountService`] business-logic layer over [`AsyncDatabase`].

use super::persistence::AsyncDatabase;
use super::repository::AccountRepository;
use crate::error::Result;

/// Higher-level account operations built on top of [`AsyncDatabase`].
///
/// Blanket-implemented for every [`AsyncDatabase`], so any backend gains these
/// operations for free.
#[allow(async_fn_in_trait)]
pub trait AccountService: AsyncDatabase {
    /// Atomically moves `amount` from account `from` to account `to`.
    ///
    /// Debits `from` then credits `to` in a single transaction; if the debit
    /// fails (e.g. insufficient funds) nothing is committed.
    async fn transfer(&self, from: i64, to: i64, amount: i64) -> Result<()> {
        self.transaction(move |tx| {
            Box::pin(async move {
                tx.debit(from, amount).await?;
                tx.credit(to, amount).await?;
                Ok(())
            })
        })
        .await
    }
}

impl<T: AsyncDatabase> AccountService for T {}
