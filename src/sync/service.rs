//! The [`AccountService`] business-logic layer over [`SyncDatabase`].

use super::persistence::SyncDatabase;
use super::repository::AccountRepository;
use crate::error::Result;

/// Higher-level account operations built on top of [`SyncDatabase`].
///
/// Blanket-implemented for every [`SyncDatabase`], so any backend gains these
/// operations for free.
pub trait AccountService: SyncDatabase {
    /// Atomically moves `amount` from account `from` to account `to`.
    ///
    /// A debit followed by a credit inside one transaction: either both apply
    /// or neither does. An insufficient balance on the debit aborts the whole
    /// transfer.
    fn transfer(&mut self, from: i64, to: i64, amount: i64) -> Result<()> {
        self.transaction(|tx| {
            tx.debit(from, amount)?;
            tx.credit(to, amount)?;
            Ok(())
        })
    }
}

impl<T: SyncDatabase> AccountService for T {}
