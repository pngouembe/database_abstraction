//! Demonstrates atomic transfers via the async interface.
//!
//! Run with: `cargo run --example async_transfer`

use database_wrapper::Error;
use database_wrapper::asynchronous::{AccountRepository, AccountService, AsyncDatabase, SqliteAsyncDatabase};

#[tokio::main]
async fn main() -> database_wrapper::Result<()> {
    let db = SqliteAsyncDatabase::connect_in_memory().await?;
    db.migrate().await?;

    // Set up two accounts: A starts with 1000 cents, B with 0.
    let (a, b) = db
        .transaction(|tx| {
            Box::pin(async move {
                let a = tx.create_account("Alice", 1000).await?;
                let b = tx.create_account("Bob", 0).await?;
                Ok((a.id, b.id))
            })
        })
        .await?;

    // A successful transfer commits.
    db.transfer(a, b, 400).await?;
    print_balances(&db, a, b).await?;

    // An over-budget transfer fails and rolls back, leaving balances unchanged.
    match db.transfer(a, b, 10_000).await {
        Err(err @ Error::InsufficientFunds { .. }) => {
            println!("transfer rejected: {err}");
        }
        other => println!("unexpected result: {other:?}"),
    }
    println!("balances after failed transfer (should be unchanged):");
    print_balances(&db, a, b).await?;

    Ok(())
}

async fn print_balances(db: &SqliteAsyncDatabase, a: i64, b: i64) -> database_wrapper::Result<()> {
    let (ba, bb) = db
        .transaction(move |tx| {
            Box::pin(async move {
                let ba = tx.balance(a).await?;
                let bb = tx.balance(b).await?;
                Ok((ba, bb))
            })
        })
        .await?;
    println!("  A = {ba}, B = {bb}");
    Ok(())
}
