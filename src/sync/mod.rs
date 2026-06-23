//! Synchronous SQLite interface backed by `rusqlite`.
//!
//! The central abstraction is the [`SyncDatabase`], which owns a
//! `rusqlite::Connection`. Units of work run inside a [`SyncTransaction`],
//! exposed either through the closure helper [`SyncDatabase::transaction`]
//! (auto commit on `Ok`, rollback on `Err`/panic) or the RAII escape hatch
//! [`SyncDatabase::begin`].
//!
//! All reads and writes are defined on the [`AccountRepository`] trait, which
//! is implemented for [`SyncTransaction`] so every operation participates in
//! the active transaction.

mod database;
mod repository;
mod transaction;

pub use database::SyncDatabase;
pub use repository::AccountRepository;
pub use transaction::SyncTransaction;
