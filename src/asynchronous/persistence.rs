//! The [`AsyncDatabase`] persistence abstraction.

use super::BoxFut;
use super::repository::AccountRepository;
use crate::error::Result;

/// An asynchronous, transactional persistence backend.
///
/// Abstracts over the concrete storage engine so implementations can be
/// swapped. Exposes only the transaction lifecycle; account operations are
/// provided by the associated [`Transaction`](AsyncDatabase::Transaction) type
/// through [`AccountRepository`].
///
/// Uses native `async fn` in traits; the returned futures are not `Send`-bound,
/// matching `AccountRepository`, so `async_fn_in_trait` is intentionally
/// allowed.
#[allow(async_fn_in_trait)]
pub trait AsyncDatabase {
    /// The transaction guard handed to a unit of work. Implements
    /// [`AccountRepository`] so every operation runs inside the transaction.
    ///
    /// Bounded by `Send` so default methods (e.g.
    /// [`AccountService::transfer`](super::AccountService::transfer)) can hold
    /// `&mut` of the guard across `await` points inside the `Send` [`BoxFut`].
    type Transaction<'c>: AccountRepository + Send;

    /// Runs `f` inside a transaction, committing on `Ok` and rolling back on
    /// `Err`.
    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a, 'c> FnOnce(&'a mut Self::Transaction<'c>) -> BoxFut<'a, T>;

    /// Begins a transaction and returns the RAII guard, which rolls back on
    /// drop unless committed.
    async fn begin(&self) -> Result<Self::Transaction<'static>>;
}
