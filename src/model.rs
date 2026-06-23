//! Shared domain model for the bank-transfer demo.

/// A bank account.
///
/// `balance` is stored as integer minor units (e.g. cents) to avoid
/// floating-point rounding issues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: i64,
    pub name: String,
    pub balance: i64,
}
