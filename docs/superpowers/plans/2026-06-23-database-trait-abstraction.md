# Database Trait Abstraction Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Introduce swappable trait abstractions (`SyncDatabase`, `AsyncDatabase`) over the two concrete persistence backends, plus an `AccountService` business-logic trait that provides `transfer` as a blanket default method.

**Architecture:** Each side (`sync`, `asynchronous`) gains a *persistence trait* exposing only the transaction lifecycle (`transaction`, `begin`) via an associated `Transaction` type bound by `AccountRepository`, and a *service trait* (`AccountService`) that supplies `transfer` as a default method built on `transaction`, blanket-implemented for every backend. The existing concrete structs are renamed to `SqliteSyncDatabase` / `SqliteAsyncDatabase` and implement the persistence trait; `migrate` and constructors stay inherent.

**Tech Stack:** Rust (edition 2024), `rusqlite` (sync), `sqlx` + `tokio` (async), `cargo test`. Refactor of an existing crate; the existing integration tests in `tests/sync.rs` and `tests/async.rs` are the behavioral specification and must stay green.

## Global Constraints

- Rust edition 2024 (from `Cargo.toml`); native `async fn` in traits is used, guarded by `#[allow(async_fn_in_trait)]` exactly as the existing `AccountRepository` does.
- No new dependencies. Do not pull in `async-trait` or `futures`.
- Concrete struct names: `SqliteSyncDatabase` (sync), `SqliteAsyncDatabase` (async). Persistence trait names: `SyncDatabase`, `AsyncDatabase`. Business-logic trait name on both sides: `AccountService`.
- `migrate` and the constructors (`open`/`open_in_memory`/`connect`/`connect_in_memory`) stay inherent on the concrete structs — do NOT move them onto the traits.
- Do not change `AccountRepository`, `Account`, `Error`, or any SQL.
- Each task ends green: `cargo test` (the whole suite) and `cargo build --examples` both pass.

---

### Task 1: Sync persistence + service traits

**Files:**
- Create: `src/sync/persistence.rs`
- Create: `src/sync/service.rs`
- Modify: `src/sync/database.rs` (rename struct, move `transaction`/`begin` into trait impl, delete inherent `transfer`)
- Modify: `src/sync/mod.rs` (declare + re-export new modules; rename struct export)
- Modify: `tests/sync.rs` (imports + struct name)
- Modify: `examples/sync_transfer.rs` (imports + struct name)

**Interfaces:**
- Consumes: `crate::sync::AccountRepository` (existing trait, methods take `&self`), `crate::sync::SyncTransaction<'conn>` (existing guard), `crate::error::Result`.
- Produces:
  - `pub trait SyncDatabase { type Transaction<'a>: AccountRepository where Self: 'a; fn transaction<T, F>(&mut self, f: F) -> Result<T> where F: FnOnce(&Self::Transaction<'_>) -> Result<T>; fn begin(&mut self) -> Result<Self::Transaction<'_>>; }`
  - `pub trait AccountService: SyncDatabase { fn transfer(&mut self, from: i64, to: i64, amount: i64) -> Result<()> { /* default */ } }` plus `impl<T: SyncDatabase> AccountService for T {}`
  - `pub struct SqliteSyncDatabase` implementing `SyncDatabase` with `type Transaction<'a> = SyncTransaction<'a>`.

- [ ] **Step 1: Create the sync persistence trait**

Create `src/sync/persistence.rs`:

```rust
//! The [`SyncDatabase`] persistence abstraction.

use super::repository::AccountRepository;
use crate::error::Result;

/// A synchronous, transactional persistence backend.
///
/// Abstracts over the concrete storage engine so implementations can be
/// swapped. Exposes only the transaction lifecycle; account operations are
/// provided by the associated [`Transaction`](SyncDatabase::Transaction) type
/// through [`AccountRepository`].
pub trait SyncDatabase {
    /// The transaction guard handed to a unit of work. Implements
    /// [`AccountRepository`] so every operation runs inside the transaction.
    type Transaction<'a>: AccountRepository
    where
        Self: 'a;

    /// Runs `f` inside a transaction, committing on `Ok` and rolling back on
    /// `Err`/panic.
    fn transaction<T, F>(&mut self, f: F) -> Result<T>
    where
        F: FnOnce(&Self::Transaction<'_>) -> Result<T>;

    /// Begins a transaction and returns the RAII guard, which rolls back on
    /// drop unless committed.
    fn begin(&mut self) -> Result<Self::Transaction<'_>>;
}
```

- [ ] **Step 2: Create the sync service trait**

Create `src/sync/service.rs`:

```rust
//! The [`AccountService`] business-logic layer over [`SyncDatabase`].

use super::persistence::SyncDatabase;
use super::repository::AccountRepository;
use crate::error::Result;

/// Higher-level account operations built on top of [`SyncDatabase`].
///
/// Blanket-implemented for every [`SyncDatabase`], so any backend gains these
/// operations for free.
pub trait AccountService: SyncDatabase {
    /// Atomically moves `amount` from account `from` to account `to`.
    ///
    /// A debit followed by a credit inside one transaction: either both apply
    /// or neither does. An insufficient balance on the debit aborts the whole
    /// transfer.
    fn transfer(&mut self, from: i64, to: i64, amount: i64) -> Result<()> {
        self.transaction(|tx| {
            tx.debit(from, amount)?;
            tx.credit(to, amount)?;
            Ok(())
        })
    }
}

impl<T: SyncDatabase> AccountService for T {}
```

- [ ] **Step 3: Rewrite `src/sync/database.rs`**

Replace the whole file with the renamed struct and the trait impl (constructors + `migrate` stay inherent; inherent `transaction`/`begin`/`transfer` are removed):

```rust
//! The [`SqliteSyncDatabase`] connection wrapper.

use std::path::Path;

use rusqlite::Connection;

use super::persistence::SyncDatabase;
use super::transaction::SyncTransaction;
use crate::error::Result;

/// A synchronous SQLite database backed by a single `rusqlite::Connection`.
///
/// Implements [`SyncDatabase`]; the transaction lifecycle and the
/// [`AccountService`](super::AccountService) operations are reached through that
/// trait. Construction and migration are backend-specific and stay inherent.
pub struct SqliteSyncDatabase {
    conn: Connection,
}

impl SqliteSyncDatabase {
    /// Opens (or creates) a database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        Ok(Self { conn })
    }

    /// Opens a private, in-memory database.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Ok(Self { conn })
    }

    /// Creates the `accounts` table if it does not already exist.
    pub fn migrate(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS accounts (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                balance INTEGER NOT NULL
            )",
            [],
        )?;
        Ok(())
    }
}

impl SyncDatabase for SqliteSyncDatabase {
    type Transaction<'a> = SyncTransaction<'a>;

    fn transaction<T, F>(&mut self, f: F) -> Result<T>
    where
        F: FnOnce(&Self::Transaction<'_>) -> Result<T>,
    {
        let tx = SyncTransaction::new(self.conn.transaction()?);
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    fn begin(&mut self) -> Result<Self::Transaction<'_>> {
        Ok(SyncTransaction::new(self.conn.transaction()?))
    }
}
```

- [ ] **Step 4: Wire up `src/sync/mod.rs`**

Replace the module declarations and re-exports so they read:

```rust
mod database;
mod persistence;
mod repository;
mod service;
mod transaction;

pub use database::SqliteSyncDatabase;
pub use persistence::SyncDatabase;
pub use repository::AccountRepository;
pub use service::AccountService;
pub use transaction::SyncTransaction;
```

Also update the module doc comment's reference to `SyncDatabase` so it points at `SqliteSyncDatabase` for the concrete connection owner (the sentence "The central abstraction is the [`SyncDatabase`], which owns a `rusqlite::Connection`" becomes "...the [`SqliteSyncDatabase`], which owns a `rusqlite::Connection`").

- [ ] **Step 5: Update `tests/sync.rs` imports and type names**

Change the import line (line 3) and the two type annotations:

```rust
use database_wrapper::sync::{AccountRepository, AccountService, SqliteSyncDatabase, SyncDatabase};
```

In `setup`, change the return type and constructor:

```rust
fn setup(a_balance: i64, b_balance: i64) -> (SqliteSyncDatabase, i64, i64) {
    let mut db = SqliteSyncDatabase::open_in_memory().unwrap();
```

In `balance`, change the parameter type:

```rust
fn balance(db: &mut SqliteSyncDatabase, id: i64) -> i64 {
```

(The `SyncDatabase` trait import is what makes `db.transaction`/`db.begin` resolve; `AccountService` is what makes `db.transfer` resolve.)

- [ ] **Step 6: Update `examples/sync_transfer.rs` imports and type names**

Change the import line (line 6):

```rust
use database_wrapper::sync::{AccountRepository, AccountService, SqliteSyncDatabase, SyncDatabase};
```

Change the constructor (line 10):

```rust
    let mut db = SqliteSyncDatabase::open_in_memory()?;
```

Change the `balance` helper signature (line 47):

```rust
fn balance(db: &mut SqliteSyncDatabase, id: i64) -> Result<i64> {
```

- [ ] **Step 7: Run the sync tests — expect PASS**

Run: `cargo test --test sync`
Expected: PASS — `commit_on_success`, `rollback_on_failure`, `raii_drop_rolls_back` all pass. These exercise `transfer` (now the `AccountService` default method) and `transaction`/`begin` (now `SyncDatabase` trait methods) against `SqliteSyncDatabase`, proving the abstraction is wired correctly.

- [ ] **Step 8: Build the example — expect PASS**

Run: `cargo build --example sync_transfer`
Expected: compiles with no errors.

- [ ] **Step 9: Commit**

```bash
git add src/sync/ tests/sync.rs examples/sync_transfer.rs
git commit -m "Add SyncDatabase + AccountService traits over rusqlite backend"
```

---

### Task 2: Async persistence + service traits

**Files:**
- Create: `src/asynchronous/persistence.rs`
- Create: `src/asynchronous/service.rs`
- Modify: `src/asynchronous/database.rs` (rename struct, move `transaction`/`begin` into trait impl, delete inherent `transfer`)
- Modify: `src/asynchronous/mod.rs` (declare + re-export new modules; rename struct export)
- Modify: `tests/async.rs` (imports + struct name)
- Modify: `examples/async_transfer.rs` (imports + struct name)

**Interfaces:**
- Consumes: `crate::asynchronous::AccountRepository` (existing trait, async methods take `&mut self`), `crate::asynchronous::AsyncTransaction<'c>` (existing guard), `crate::asynchronous::BoxFut<'a, T>` (existing pinned-future alias), `crate::error::Result`.
- Produces:
  - `pub trait AsyncDatabase { type Transaction<'c>: AccountRepository; async fn transaction<T, F>(&self, f: F) -> Result<T> where F: for<'a, 'c> FnOnce(&'a mut Self::Transaction<'c>) -> BoxFut<'a, T>; async fn begin(&self) -> Result<Self::Transaction<'static>>; }`
  - `pub trait AccountService: AsyncDatabase { async fn transfer(&self, from: i64, to: i64, amount: i64) -> Result<()> { /* default */ } }` plus `impl<T: AsyncDatabase> AccountService for T {}`
  - `pub struct SqliteAsyncDatabase` implementing `AsyncDatabase` with `type Transaction<'c> = AsyncTransaction<'c>`.

- [ ] **Step 1: Create the async persistence trait**

Create `src/asynchronous/persistence.rs`:

```rust
//! The [`AsyncDatabase`] persistence abstraction.

use super::BoxFut;
use super::repository::AccountRepository;
use crate::error::Result;

/// An asynchronous, transactional persistence backend.
///
/// Abstracts over the concrete storage engine so implementations can be
/// swapped. Exposes only the transaction lifecycle; account operations are
/// provided by the associated [`Transaction`](AsyncDatabase::Transaction) type
/// through [`AccountRepository`].
///
/// Uses native `async fn` in traits; the returned futures are not `Send`-bound,
/// matching `AccountRepository`, so `async_fn_in_trait` is intentionally
/// allowed.
#[allow(async_fn_in_trait)]
pub trait AsyncDatabase {
    /// The transaction guard handed to a unit of work. Implements
    /// [`AccountRepository`] so every operation runs inside the transaction.
    type Transaction<'c>: AccountRepository;

    /// Runs `f` inside a transaction, committing on `Ok` and rolling back on
    /// `Err`.
    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a, 'c> FnOnce(&'a mut Self::Transaction<'c>) -> BoxFut<'a, T>;

    /// Begins a transaction and returns the RAII guard, which rolls back on
    /// drop unless committed.
    async fn begin(&self) -> Result<Self::Transaction<'static>>;
}
```

- [ ] **Step 2: Create the async service trait**

Create `src/asynchronous/service.rs`:

```rust
//! The [`AccountService`] business-logic layer over [`AsyncDatabase`].

use super::persistence::AsyncDatabase;
use super::repository::AccountRepository;
use crate::error::Result;

/// Higher-level account operations built on top of [`AsyncDatabase`].
///
/// Blanket-implemented for every [`AsyncDatabase`], so any backend gains these
/// operations for free.
#[allow(async_fn_in_trait)]
pub trait AccountService: AsyncDatabase {
    /// Atomically moves `amount` from account `from` to account `to`.
    ///
    /// Debits `from` then credits `to` in a single transaction; if the debit
    /// fails (e.g. insufficient funds) nothing is committed.
    async fn transfer(&self, from: i64, to: i64, amount: i64) -> Result<()> {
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

impl<T: AsyncDatabase> AccountService for T {}
```

- [ ] **Step 3: Rewrite `src/asynchronous/database.rs`**

Replace the whole file with the renamed struct and the trait impl (constructors + `migrate` stay inherent; inherent `transaction`/`begin`/`transfer` are removed):

```rust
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
```

- [ ] **Step 4: Wire up `src/asynchronous/mod.rs`**

Add the two new module declarations and re-exports, and rename the struct export. The `BoxFut` type alias and module doc stay. The declarations/exports become:

```rust
mod database;
mod persistence;
mod repository;
mod service;
mod transaction;

pub use database::SqliteAsyncDatabase;
pub use persistence::AsyncDatabase;
pub use repository::AccountRepository;
pub use service::AccountService;
pub use transaction::AsyncTransaction;
```

Leave the existing `BoxFut` definition and its doc comment at the bottom of the file unchanged.

- [ ] **Step 5: Update `tests/async.rs` imports and type names**

Change the import line (line 4):

```rust
use database_wrapper::asynchronous::{AccountRepository, AccountService, AsyncDatabase, SqliteAsyncDatabase};
```

In `setup`, change the return type and constructor:

```rust
async fn setup(a_balance: i64, b_balance: i64) -> (SqliteAsyncDatabase, i64, i64) {
    let db = SqliteAsyncDatabase::connect_in_memory().await.unwrap();
```

In `balance`, change the parameter type:

```rust
async fn balance(db: &SqliteAsyncDatabase, id: i64) -> i64 {
```

- [ ] **Step 6: Update `examples/async_transfer.rs` imports and type names**

Change the import line (line 6):

```rust
use database_wrapper::asynchronous::{AccountRepository, AccountService, AsyncDatabase, SqliteAsyncDatabase};
```

Change the constructor (line 10):

```rust
    let db = SqliteAsyncDatabase::connect_in_memory().await?;
```

Change the `print_balances` helper signature (line 41):

```rust
async fn print_balances(db: &SqliteAsyncDatabase, a: i64, b: i64) -> database_wrapper::Result<()> {
```

- [ ] **Step 7: Build the library — expect PASS, watch for the GAT-under-higher-rank risk**

Run: `cargo build`
Expected: compiles with no errors.

If it FAILS with an error pointing at the higher-ranked closure bound `for<'a, 'c> FnOnce(&'a mut Self::Transaction<'c>) -> BoxFut<'a, T>` and the associated type `Transaction<'c>` (e.g. "higher-ranked lifetime error" or the compiler unable to resolve the GAT under `for<'c>`), apply the documented fallback: pin the async transaction to `'static` and drop the GAT lifetime parameter. Make exactly these three edits, then re-run `cargo build`:

In `src/asynchronous/persistence.rs`, change the associated type and both signatures to:

```rust
    type Transaction: AccountRepository;

    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a> FnOnce(&'a mut Self::Transaction) -> BoxFut<'a, T>;

    async fn begin(&self) -> Result<Self::Transaction>;
```

In `src/asynchronous/database.rs`, change the impl's associated type to:

```rust
    type Transaction = AsyncTransaction<'static>;
```

(The closure bodies and `pool.begin()` already produce `AsyncTransaction<'static>`, so nothing else changes. `service.rs` is unaffected — it never names the lifetime.)

- [ ] **Step 8: Run the async tests — expect PASS**

Run: `cargo test --test async`
Expected: PASS — `transfer_commits_on_success`, `transfer_rolls_back_on_failure`, `raii_guard_rolls_back_on_drop` all pass, exercising `transfer` (the `AccountService` default) and `transaction`/`begin` (the `AsyncDatabase` trait) against `SqliteAsyncDatabase`.

- [ ] **Step 9: Build the example — expect PASS**

Run: `cargo build --example async_transfer`
Expected: compiles with no errors.

- [ ] **Step 10: Run the full suite and commit**

Run: `cargo test` — Expected: all sync and async tests pass.

```bash
git add src/asynchronous/ tests/async.rs examples/async_transfer.rs
git commit -m "Add AsyncDatabase + AccountService traits over sqlx backend"
```

---

## Self-Review

**Spec coverage:**
- Persistence traits (`SyncDatabase`/`AsyncDatabase`) with `transaction`+`begin` and an `AccountRepository`-bound associated transaction type → Task 1 Step 1, Task 2 Step 1. ✓
- Concrete structs renamed to `SqliteSyncDatabase`/`SqliteAsyncDatabase`, implement the trait, keep `migrate`/constructors inherent → Task 1 Step 3, Task 2 Step 3. ✓
- `AccountService` business-logic trait with `transfer` as a default method + blanket impl → Task 1 Step 2, Task 2 Step 2. ✓
- Module exports updated → Task 1 Step 4, Task 2 Step 4. ✓
- Call-site impact (4 files: imports → add `AccountService` + trait, rename struct) → Task 1 Steps 5–6, Task 2 Steps 5–6. ✓
- Documented async type-system fallback (drop GAT lifetime, pin `'static`) → Task 2 Step 7. ✓
- Testing: existing integration tests stay green and exercise transfer through the trait → Task 1 Step 7, Task 2 Step 8. ✓
- Out of scope (no mock backend, no `migrate`/constructors on traits, no `AccountRepository`/`Account`/`Error` changes) → respected; no task touches those. ✓

**Placeholder scan:** No TBD/TODO/"handle edge cases"; every code step shows complete file or exact edit. ✓

**Type consistency:** `SqliteSyncDatabase`/`SqliteAsyncDatabase`, `SyncDatabase`/`AsyncDatabase` (traits), `AccountService`, `SyncTransaction`/`AsyncTransaction`, `BoxFut`, `type Transaction<'a>`/`type Transaction<'c>` used consistently across production code, tests, examples, and the fallback. ✓
