//! The [`SqliteSyncDatabase`] connection wrapper.

use std::path::Path;

use rusqlite::Connection;

use super::persistence::SyncDatabase;
use super::transaction::SyncTransaction;
use crate::error::Result;

/// A synchronous SQLite database backed by a single `rusqlite::Connection`.
///
/// Implements [`SyncDatabase`]; the transaction lifecycle and the
/// [`AccountService`](super::AccountService) operations are reached through that
/// trait. Construction and migration are backend-specific and stay inherent.
pub struct SqliteSyncDatabase {
    conn: Connection,
}

impl SqliteSyncDatabase {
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
}

impl SyncDatabase for SqliteSyncDatabase {
    type Transaction<'a> = SyncTransaction<'a>;

    fn transaction<T, F>(&mut self, f: F) -> Result<T>
    where
        F: FnOnce(&Self::Transaction<'_>) -> Result<T>,
    {
        let tx = SyncTransaction::new(self.conn.transaction()?);
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    fn begin(&mut self) -> Result<Self::Transaction<'_>> {
        Ok(SyncTransaction::new(self.conn.transaction()?))
    }
}
