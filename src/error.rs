//! Shared error type for both the sync and async interfaces.

use thiserror::Error;

/// Errors produced by either interface.
///
/// Driver errors are wrapped via `From` so `?` works directly. Domain errors
/// ([`Error::AccountNotFound`], [`Error::InsufficientFunds`]) returned from
/// inside a transaction closure trigger an automatic rollback.
#[derive(Debug, Error)]
pub enum Error {
    /// Underlying `rusqlite` (sync) error.
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Underlying `sqlx` (async) error.
    #[error("sqlx error: {0}")]
    Sqlx(#[from] sqlx::Error),

    /// No account exists with the given id.
    #[error("account {0} not found")]
    AccountNotFound(i64),

    /// A debit was attempted that exceeds the account balance.
    #[error("account {account} has insufficient funds: balance {balance}, requested {requested}")]
    InsufficientFunds {
        account: i64,
        balance: i64,
        requested: i64,
    },
}

/// Convenience alias used throughout both interfaces.
pub type Result<T> = std::result::Result<T, Error>;
