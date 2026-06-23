//! Atomicity tests for the async interface.

use database_wrapper::Error;
use database_wrapper::asynchronous::{AccountRepository, AccountService, AsyncDatabase, SqliteAsyncDatabase};

/// Create a migrated in-memory database with accounts A and B at the given
/// starting balances, returning the database and the two ids.
async fn setup(a_balance: i64, b_balance: i64) -> (SqliteAsyncDatabase, i64, i64) {
    let db = SqliteAsyncDatabase::connect_in_memory().await.unwrap();
    db.migrate().await.unwrap();
    let (a, b) = db
        .transaction(move |tx| {
            Box::pin(async move {
                let a = tx.create_account("A", a_balance).await?;
                let b = tx.create_account("B", b_balance).await?;
                Ok((a.id, b.id))
            })
        })
        .await
        .unwrap();
    (db, a, b)
}

async fn balance(db: &SqliteAsyncDatabase, id: i64) -> i64 {
    db.transaction(move |tx| Box::pin(async move { tx.balance(id).await }))
        .await
        .unwrap()
}

#[tokio::test]
async fn transfer_commits_on_success() {
    let (db, a, b) = setup(1000, 0).await;

    db.transfer(a, b, 400).await.unwrap();

    assert_eq!(balance(&db, a).await, 600);
    assert_eq!(balance(&db, b).await, 400);
}

#[tokio::test]
async fn transfer_rolls_back_on_failure() {
    let (db, a, b) = setup(100, 0).await;

    let err = db.transfer(a, b, 400).await.unwrap_err();
    assert!(
        matches!(err, Error::InsufficientFunds { .. }),
        "expected InsufficientFunds, got {err:?}"
    );

    // Balances must be untouched: the debit never committed.
    assert_eq!(balance(&db, a).await, 100);
    assert_eq!(balance(&db, b).await, 0);
}

#[tokio::test]
async fn raii_guard_rolls_back_on_drop() {
    let (db, a, _b) = setup(1000, 0).await;

    {
        let mut tx = db.begin().await.unwrap();
        tx.debit(a, 250).await.unwrap();
        // Drop without committing: the transaction must roll back.
    }

    assert_eq!(balance(&db, a).await, 1000);
}
