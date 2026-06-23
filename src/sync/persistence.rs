//! The [`SyncDatabase`] persistence abstraction.

use super::repository::AccountRepository;
use crate::error::Result;

/// A synchronous, transactional persistence backend.
///
/// Abstracts over the concrete storage engine so implementations can be
/// swapped. Exposes only the transaction lifecycle; account operations are
/// provided by the associated [`Transaction`](SyncDatabase::Transaction) type
/// through [`AccountRepository`].
pub trait SyncDatabase {
    /// The transaction guard handed to a unit of work. Implements
    /// [`AccountRepository`] so every operation runs inside the transaction.
    type Transaction<'a>: AccountRepository
    where
        Self: 'a;

    /// Runs `f` inside a transaction, committing on `Ok` and rolling back on
    /// `Err`/panic.
    fn transaction<T, F>(&mut self, f: F) -> Result<T>
    where
        F: FnOnce(&Self::Transaction<'_>) -> Result<T>;

    /// Begins a transaction and returns the RAII guard, which rolls back on
    /// drop unless committed.
    fn begin(&mut self) -> Result<Self::Transaction<'_>>;
}
