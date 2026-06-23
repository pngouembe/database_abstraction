//! Asynchronous SQLite interface backed by `sqlx` (tokio).
//!
//! The central design criterion is **atomic transactions**: a unit of work
//! either fully commits or fully rolls back. Two entry points are offered:
//!
//! - [`AsyncDatabase::transaction`] — the primary closure-based helper that
//!   auto-commits on `Ok` and rolls back on `Err`.
//! - [`AsyncDatabase::begin`] — a RAII guard escape hatch that rolls back on
//!   drop unless [`AsyncTransaction::commit`] is called explicitly.
//!
//! Account operations live on the [`AccountRepository`] trait, implemented for
//! [`AsyncTransaction`] so every query runs inside a transaction.

mod database;
mod persistence;
mod repository;
mod service;
mod transaction;

pub use database::SqliteAsyncDatabase;
pub use persistence::AsyncDatabase;
pub use repository::AccountRepository;
pub use service::AccountService;
pub use transaction::AsyncTransaction;

/// A boxed, pinned future returning a [`Result`](crate::Result).
///
/// Defined locally (rather than pulling in the `futures` crate) so transaction
/// closures can name the future type they return. `Send`-bound so the boxed
/// work can cross threads; [`AccountRepository`]'s futures are `Send` to match.
pub type BoxFut<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = crate::Result<T>> + Send + 'a>>;
