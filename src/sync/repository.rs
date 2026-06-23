//! The [`AccountRepository`] trait and its implementation for transactions.

use rusqlite::OptionalExtension;

use super::transaction::SyncTransaction;
use crate::error::{Error, Result};
use crate::model::Account;

/// Account reads and writes, all scoped to an active transaction.
///
/// Implemented for [`SyncTransaction`] so every operation participates in the
/// surrounding transaction and is rolled back atomically on failure.
pub trait AccountRepository {
    /// Inserts a new account and returns it (with its assigned id).
    fn create_account(&self, name: &str, initial_balance: i64) -> Result<Account>;

    /// Fetches an account by id.
    ///
    /// Returns [`Error::AccountNotFound`] if no such account exists.
    fn get_account(&self, id: i64) -> Result<Account>;

    /// Returns the current balance of account `id`.
    fn balance(&self, id: i64) -> Result<i64>;

    /// Subtracts `amount` from account `id`.
    ///
    /// Returns [`Error::InsufficientFunds`] if the balance is below `amount`.
    fn debit(&self, id: i64, amount: i64) -> Result<()>;

    /// Adds `amount` to account `id`.
    fn credit(&self, id: i64, amount: i64) -> Result<()>;
}

impl AccountRepository for SyncTransaction<'_> {
    fn create_account(&self, name: &str, initial_balance: i64) -> Result<Account> {
        self.tx.execute(
            "INSERT INTO accounts (name, balance) VALUES (?1, ?2)",
            (name, initial_balance),
        )?;
        let id = self.tx.last_insert_rowid();
        Ok(Account {
            id,
            name: name.to_owned(),
            balance: initial_balance,
        })
    }

    fn get_account(&self, id: i64) -> Result<Account> {
        self.tx
            .query_row(
                "SELECT id, name, balance FROM accounts WHERE id = ?1",
                [id],
                |row| {
                    Ok(Account {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        balance: row.get(2)?,
                    })
                },
            )
            .optional()?
            .ok_or(Error::AccountNotFound(id))
    }

    fn balance(&self, id: i64) -> Result<i64> {
        self.tx
            .query_row("SELECT balance FROM accounts WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .ok_or(Error::AccountNotFound(id))
    }

    fn debit(&self, id: i64, amount: i64) -> Result<()> {
        let balance = self.balance(id)?;
        if balance < amount {
            return Err(Error::InsufficientFunds {
                account: id,
                balance,
                requested: amount,
            });
        }
        self.tx.execute(
            "UPDATE accounts SET balance = balance - ?1 WHERE id = ?2",
            (amount, id),
        )?;
        Ok(())
    }

    fn credit(&self, id: i64, amount: i64) -> Result<()> {
        // Ensure the account exists so a credit to a missing account is an error.
        self.balance(id)?;
        self.tx.execute(
            "UPDATE accounts SET balance = balance + ?1 WHERE id = ?2",
            (amount, id),
        )?;
        Ok(())
    }
}
