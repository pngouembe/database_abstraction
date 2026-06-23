//! The [`SyncDatabase`] connection wrapper and transaction helpers.

use std::path::Path;

use rusqlite::Connection;

use super::repository::AccountRepository;
use super::transaction::SyncTransaction;
use crate::error::Result;

/// A synchronous SQLite database backed by a single `rusqlite::Connection`.
///
/// Use [`transaction`] for the common case (closure runs inside a transaction
/// that commits on `Ok` and rolls back on `Err`/panic), or [`begin`] for a
/// RAII guard you commit manually.
///
/// [`transaction`]: SyncDatabase::transaction
/// [`begin`]: SyncDatabase::begin
pub struct SyncDatabase {
    conn: Connection,
}

impl SyncDatabase {
    /// Opens (or creates) a database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        Ok(Self { conn })
    }

    /// Opens a private, in-memory database.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Ok(Self { conn })
    }

    /// Creates the `accounts` table if it does not already exist.
    pub fn migrate(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS accounts (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                balance INTEGER NOT NULL
            )",
            [],
        )?;
        Ok(())
    }

    /// Runs `f` inside a transaction.
    ///
    /// The transaction commits if `f` returns `Ok`, and rolls back if `f`
    /// returns `Err`. A panic inside `f` also rolls back: the
    /// `rusqlite::Transaction` rolls back when dropped, and we do not catch
    /// the unwind.
    pub fn transaction<T, F>(&mut self, f: F) -> Result<T>
    where
        F: FnOnce(&SyncTransaction) -> Result<T>,
    {
        let tx = SyncTransaction::new(self.conn.transaction()?);
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// Begins a transaction and returns the RAII guard.
    ///
    /// The guard rolls back on drop unless [`SyncTransaction::commit`] is
    /// called.
    pub fn begin(&mut self) -> Result<SyncTransaction<'_>> {
        Ok(SyncTransaction::new(self.conn.transaction()?))
    }

    /// Atomically moves `amount` from account `from` to account `to`.
    ///
    /// Implemented as a debit followed by a credit inside a single
    /// transaction, so either both succeed or neither does. An insufficient
    /// balance on the debit aborts the whole transfer.
    pub fn transfer(&mut self, from: i64, to: i64, amount: i64) -> Result<()> {
        self.transaction(|tx| {
            tx.debit(from, amount)?;
            tx.credit(to, amount)?;
            Ok(())
        })
    }
}
