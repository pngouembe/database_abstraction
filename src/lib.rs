//! Experimental sync + async interfaces that abstract a SQLite database.
//!
//! The central design criterion is **atomic transactions**: a unit of work
//! either fully commits or fully rolls back. Two parallel modules expose
//! analogous APIs:
//!
//! - [`sync`] — synchronous interface backed by `rusqlite`.
//! - [`asynchronous`] — asynchronous interface backed by `sqlx` (tokio).
//!
//! Both expose a closure-based transaction helper (auto commit on `Ok`,
//! rollback on `Err`/panic) plus a RAII guard escape hatch.

pub mod error;
pub mod model;

pub mod asynchronous;
pub mod sync;

pub use error::{Error, Result};
pub use model::Account;
