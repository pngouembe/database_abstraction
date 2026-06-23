//! The [`SqliteAsyncDatabase`] handle: connection pool and migrations.

use sqlx::SqlitePool;
use sqlx::sqlite::SqlitePoolOptions;

use super::BoxFut;
use super::persistence::AsyncDatabase;
use super::transaction::AsyncTransaction;
use crate::error::Result;

/// An async handle to a SQLite database, backed by a `sqlx` connection pool.
///
/// Implements [`AsyncDatabase`]; the transaction lifecycle and the
/// [`AccountService`](super::AccountService) operations are reached through that
/// trait. Connection and migration are backend-specific and stay inherent.
pub struct SqliteAsyncDatabase {
    pool: SqlitePool,
}

impl SqliteAsyncDatabase {
    /// Connect to the database at `url` (e.g. `"sqlite:bank.db"`).
    pub async fn connect(url: &str) -> Result<Self> {
        let pool = SqlitePool::connect(url).await?;
        Ok(Self { pool })
    }

    /// Connect to a private, in-memory database.
    ///
    /// A single connection is used so the schema persists across calls (each
    /// fresh `sqlite::memory:` connection would otherwise see an empty
    /// database).
    pub async fn connect_in_memory() -> Result<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        Ok(Self { pool })
    }

    /// Create the `accounts` table if it does not already exist.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS accounts (\
                 id INTEGER PRIMARY KEY, \
                 name TEXT NOT NULL, \
                 balance INTEGER NOT NULL\
             )",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

impl AsyncDatabase for SqliteAsyncDatabase {
    type Transaction<'c> = AsyncTransaction<'c>;

    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a, 'c> FnOnce(&'a mut Self::Transaction<'c>) -> BoxFut<'a, T>,
    {
        let mut tx = AsyncTransaction::new(self.pool.begin().await?);
        let result = f(&mut tx).await;
        match result {
            Ok(value) => {
                tx.commit().await?;
                Ok(value)
            }
            Err(err) => {
                drop(tx);
                Err(err)
            }
        }
    }

    async fn begin(&self) -> Result<Self::Transaction<'static>> {
        Ok(AsyncTransaction::new(self.pool.begin().await?))
    }
}
