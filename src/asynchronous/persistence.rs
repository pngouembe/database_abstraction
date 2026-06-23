//! The [`AsyncDatabase`] persistence abstraction.

use super::repository::AccountRepository;
use crate::error::Result;

/// An asynchronous, transactional persistence backend.
///
/// Abstracts over the concrete storage engine so implementations can be
/// swapped. Exposes only the transaction lifecycle; account operations are
/// provided by the associated [`Transaction`](AsyncDatabase::Transaction) type
/// through [`AccountRepository`].
///
/// The `transaction`/`begin` methods use native `async fn` in traits; their
/// futures are not `Send`-bound (this handle drives them on the current task),
/// so `async_fn_in_trait` is intentionally allowed.
#[allow(async_fn_in_trait)]
pub trait AsyncDatabase {
    /// The transaction guard handed to a unit of work. Implements
    /// [`AccountRepository`] so every operation runs inside the transaction.
    ///
    /// Bounded by `Send` so the guard, and futures holding it across `await`
    /// points, can be driven across threads (e.g. `tokio::spawn`).
    type Transaction<'c>: AccountRepository + Send;

    /// Runs `f` inside a transaction, committing on `Ok` and rolling back on
    /// `Err`.
    ///
    /// `f` is an async closure; it receives `&mut` of the transaction guard and
    /// its body may `await` repository calls directly — no `Box::pin` needed.
    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a, 'c> AsyncFnOnce(&'a mut Self::Transaction<'c>) -> Result<T>;

    /// Begins a transaction and returns the RAII guard, which rolls back on
    /// drop unless committed.
    async fn begin(&self) -> Result<Self::Transaction<'static>>;
}
