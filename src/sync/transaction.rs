//! The [`SyncTransaction`] guard wrapping a `rusqlite::Transaction`.

use rusqlite::Transaction;

use crate::error::Result;

/// An active database transaction.
///
/// Wraps a `rusqlite::Transaction`. All [`AccountRepository`] operations run
/// against this transaction. On drop without an explicit [`commit`] the
/// underlying transaction rolls back (rusqlite's default `DropBehavior`),
/// which also makes panics safe — the work is discarded.
///
/// [`commit`]: SyncTransaction::commit
/// [`AccountRepository`]: crate::sync::AccountRepository
pub struct SyncTransaction<'conn> {
    pub(crate) tx: Transaction<'conn>,
}

impl<'conn> SyncTransaction<'conn> {
    /// Wraps a raw `rusqlite::Transaction`.
    pub(crate) fn new(tx: Transaction<'conn>) -> Self {
        Self { tx }
    }

    /// Commits the transaction, persisting all changes.
    ///
    /// Consumes the guard so it can no longer be used afterwards.
    pub fn commit(self) -> Result<()> {
        self.tx.commit()?;
        Ok(())
    }
}
