//! The [`AsyncDatabase`] handle: connection pool, migrations, and the
//! transaction entry points.

use sqlx::SqlitePool;
use sqlx::sqlite::SqlitePoolOptions;

use super::repository::AccountRepository;
use super::transaction::AsyncTransaction;
use super::BoxFut;
use crate::error::Result;

/// An async handle to a SQLite database, backed by a `sqlx` connection pool.
///
/// Clone-free; share by reference. All mutating work goes through a transaction
/// obtained via [`transaction`](AsyncDatabase::transaction) (closure helper) or
/// [`begin`](AsyncDatabase::begin) (RAII guard).
pub struct AsyncDatabase {
    pool: SqlitePool,
}

impl AsyncDatabase {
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

    /// Run `f` inside a transaction, committing on `Ok` and rolling back on
    /// `Err`.
    ///
    /// This is the primary API. The closure receives a mutable reference to an
    /// [`AsyncTransaction`] and returns a boxed future; awaiting each repository
    /// call in order lets several `&mut` operations run sequentially in one
    /// atomic unit of work.
    pub async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a, 'c> FnOnce(&'a mut AsyncTransaction<'c>) -> BoxFut<'a, T>,
    {
        let mut tx = AsyncTransaction::new(self.pool.begin().await?);
        // The closure borrows `tx` only for the duration of its future; once
        // awaited the borrow ends, so `tx` is free to commit or drop.
        let result = f(&mut tx).await;
        match result {
            Ok(value) => {
                tx.commit().await?;
                Ok(value)
            }
            Err(err) => {
                // Dropping `tx` rolls back; do it explicitly for clarity.
                drop(tx);
                Err(err)
            }
        }
    }

    /// Begin a transaction and return a RAII guard.
    ///
    /// The guard rolls back on drop unless [`AsyncTransaction::commit`] is
    /// called. Prefer [`transaction`](AsyncDatabase::transaction) for the common
    /// auto commit/rollback case; this escape hatch is for control flow that a
    /// closure cannot express.
    pub async fn begin(&self) -> Result<AsyncTransaction<'static>> {
        Ok(AsyncTransaction::new(self.pool.begin().await?))
    }

    /// Atomically move `amount` from one account to another.
    ///
    /// Debits `from` then credits `to` in a single transaction; if the debit
    /// fails (e.g. insufficient funds) nothing is committed.
    pub async fn transfer(&self, from: i64, to: i64, amount: i64) -> Result<()> {
        self.transaction(move |tx| {
            Box::pin(async move {
                tx.debit(from, amount).await?;
                tx.credit(to, amount).await?;
                Ok(())
            })
        })
        .await
    }
}
