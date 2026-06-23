//! Integration tests proving the sync interface is atomic.

use database_wrapper::sync::{AccountRepository, AccountService, SqliteSyncDatabase, SyncDatabase};
use database_wrapper::Error;

/// Sets up an in-memory db with accounts A and B at the given balances.
fn setup(a_balance: i64, b_balance: i64) -> (SqliteSyncDatabase, i64, i64) {
    let mut db = SqliteSyncDatabase::open_in_memory().unwrap();
    db.migrate().unwrap();
    let (a, b) = db
        .transaction(|tx| {
            let a = tx.create_account("A", a_balance)?;
            let b = tx.create_account("B", b_balance)?;
            Ok((a.id, b.id))
        })
        .unwrap();
    (db, a, b)
}

fn balance(db: &mut SqliteSyncDatabase, id: i64) -> i64 {
    db.transaction(|tx| tx.balance(id)).unwrap()
}

#[test]
fn commit_on_success() {
    let (mut db, a, b) = setup(1000, 0);
    db.transfer(a, b, 400).unwrap();
    assert_eq!(balance(&mut db, a), 600);
    assert_eq!(balance(&mut db, b), 400);
}

#[test]
fn rollback_on_failure() {
    let (mut db, a, b) = setup(100, 0);
    let err = db.transfer(a, b, 400).unwrap_err();
    assert!(
        matches!(
            err,
            Error::InsufficientFunds {
                requested: 400,
                balance: 100,
                ..
            }
        ),
        "expected InsufficientFunds, got {err:?}"
    );
    // The debit on A must have been rolled back along with the failed transfer.
    assert_eq!(balance(&mut db, a), 100);
    assert_eq!(balance(&mut db, b), 0);
}

#[test]
fn raii_drop_rolls_back() {
    let (mut db, a, _b) = setup(500, 0);
    {
        let tx = db.begin().unwrap();
        tx.debit(a, 200).unwrap();
        // Drop `tx` without committing -> rollback.
    }
    assert_eq!(balance(&mut db, a), 500);
}
