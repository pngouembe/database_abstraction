//! The [`AsyncTransaction`] guard wrapping a `sqlx` transaction.

use crate::error::Result;

/// An in-progress database transaction.
///
/// Wraps a `sqlx` [`Transaction`](sqlx::Transaction), which rolls back
/// automatically when dropped. Call [`commit`](AsyncTransaction::commit) to
/// persist the work instead.
///
/// Account operations are provided by the
/// [`AccountRepository`](super::AccountRepository) trait, implemented for this
/// type. They take `&mut self` because `sqlx` executors borrow the underlying
/// transaction mutably.
pub struct AsyncTransaction<'c> {
    pub(crate) tx: sqlx::Transaction<'c, sqlx::Sqlite>,
}

impl<'c> AsyncTransaction<'c> {
    /// Wrap a raw `sqlx` transaction.
    pub(crate) fn new(tx: sqlx::Transaction<'c, sqlx::Sqlite>) -> Self {
        Self { tx }
    }

    /// Commit the transaction, persisting all work performed through it.
    ///
    /// Consumes the guard so it can no longer be used afterwards. If this is
    /// never called the guard rolls back on drop.
    pub async fn commit(self) -> Result<()> {
        self.tx.commit().await?;
        Ok(())
    }
}
