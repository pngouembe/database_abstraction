//! Demonstrates the synchronous atomic-transfer API.
//!
//! Runs a successful transfer, then an over-budget transfer that fails and
//! rolls back, leaving both balances untouched.

use database_wrapper::sync::{AccountRepository, AccountService, SqliteSyncDatabase, SyncDatabase};
use database_wrapper::{Error, Result};

fn main() -> Result<()> {
    let mut db = SqliteSyncDatabase::open_in_memory()?;
    db.migrate()?;

    // Seed two accounts inside a transaction.
    let (a, b) = db.transaction(|tx| {
        let a = tx.create_account("Alice", 1000)?;
        let b = tx.create_account("Bob", 0)?;
        Ok((a.id, b.id))
    })?;

    println!("Initial: A = {}, B = {}", balance(&mut db, a)?, balance(&mut db, b)?);

    // Successful transfer.
    db.transfer(a, b, 400)?;
    println!(
        "After transfer(A, B, 400): A = {}, B = {}",
        balance(&mut db, a)?,
        balance(&mut db, b)?
    );

    // Over-budget transfer: must fail and roll back.
    match db.transfer(a, b, 10_000) {
        Ok(()) => println!("Unexpected: transfer succeeded"),
        Err(e @ Error::InsufficientFunds { .. }) => println!("Expected failure: {e}"),
        Err(e) => return Err(e),
    }

    println!(
        "After failed transfer (unchanged): A = {}, B = {}",
        balance(&mut db, a)?,
        balance(&mut db, b)?
    );

    Ok(())
}

/// Reads a single account balance inside a short transaction.
fn balance(db: &mut SqliteSyncDatabase, id: i64) -> Result<i64> {
    db.transaction(|tx| tx.balance(id))
}
