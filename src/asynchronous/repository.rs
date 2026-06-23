//! The [`AccountRepository`] trait: account operations that run inside a
//! transaction.

use super::transaction::AsyncTransaction;
use crate::error::{Error, Result};
use crate::model::Account;

/// Account operations performed inside a transaction.
///
/// Implemented for [`AsyncTransaction`] so that every operation participates in
/// the surrounding atomic unit of work. Methods take `&mut self` because the
/// underlying `sqlx` executor borrows the transaction mutably.
///
/// Uses native `async fn` in traits (edition 2024). The returned futures are
/// not `Send`-bound; this crate only drives them on the current task, so the
/// `async_fn_in_trait` lint is intentionally allowed.
#[allow(async_fn_in_trait)]
pub trait AccountRepository {
    /// Insert a new account and return it (with its assigned id).
    async fn create_account(&mut self, name: &str, initial_balance: i64) -> Result<Account>;

    /// Fetch an account by id, or [`Error::AccountNotFound`] if it does not
    /// exist.
    async fn get_account(&mut self, id: i64) -> Result<Account>;

    /// Return the current balance of an account.
    async fn balance(&mut self, id: i64) -> Result<i64>;

    /// Subtract `amount` from an account's balance.
    ///
    /// Returns [`Error::InsufficientFunds`] if the balance is below `amount`.
    async fn debit(&mut self, id: i64, amount: i64) -> Result<()>;

    /// Add `amount` to an account's balance.
    async fn credit(&mut self, id: i64, amount: i64) -> Result<()>;
}

impl AccountRepository for AsyncTransaction<'_> {
    async fn create_account(&mut self, name: &str, initial_balance: i64) -> Result<Account> {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO accounts (name, balance) VALUES (?, ?) RETURNING id",
        )
        .bind(name)
        .bind(initial_balance)
        .fetch_one(&mut *self.tx)
        .await?;

        Ok(Account {
            id,
            name: name.to_owned(),
            balance: initial_balance,
        })
    }

    async fn get_account(&mut self, id: i64) -> Result<Account> {
        let row: Option<(i64, String, i64)> =
            sqlx::query_as("SELECT id, name, balance FROM accounts WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *self.tx)
                .await?;

        match row {
            Some((id, name, balance)) => Ok(Account { id, name, balance }),
            None => Err(Error::AccountNotFound(id)),
        }
    }

    async fn balance(&mut self, id: i64) -> Result<i64> {
        let balance: Option<i64> =
            sqlx::query_scalar("SELECT balance FROM accounts WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *self.tx)
                .await?;

        balance.ok_or(Error::AccountNotFound(id))
    }

    async fn debit(&mut self, id: i64, amount: i64) -> Result<()> {
        let balance = self.balance(id).await?;
        if balance < amount {
            return Err(Error::InsufficientFunds {
                account: id,
                balance,
                requested: amount,
            });
        }

        sqlx::query("UPDATE accounts SET balance = balance - ? WHERE id = ?")
            .bind(amount)
            .bind(id)
            .execute(&mut *self.tx)
            .await?;
        Ok(())
    }

    async fn credit(&mut self, id: i64, amount: i64) -> Result<()> {
        // Ensure the account exists so a credit to a missing id is an error
        // rather than a silent no-op.
        self.balance(id).await?;

        sqlx::query("UPDATE accounts SET balance = balance + ? WHERE id = ?")
            .bind(amount)
            .bind(id)
            .execute(&mut *self.tx)
            .await?;
        Ok(())
    }
}
