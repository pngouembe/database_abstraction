# SQLite Sync + Async Interface Experiment — Design

Date: 2026-06-23

## Goal

Experiment with building two parallel interfaces that abstract a SQLite
database — one **synchronous**, one **asynchronous** — where the central design
criterion is **atomic transactions**: a unit of work either fully commits or
fully rolls back. Ship runnable examples and tests for both.

## Decisions

- **Crate stack:** sync layer on `rusqlite`; async layer on `sqlx` (SQLite,
  tokio runtime). Each layer uses the idiomatic crate for its world.
- **Transaction API:** closure-based primary form (auto commit on `Ok`, rollback
  on `Err`/panic) plus a RAII guard escape hatch (`begin()` … `commit()`, drop =
  rollback).
- **Structure:** parallel `sync` and `asynchronous` modules with analogous APIs,
  not a unified trait (avoids async-in-trait friction; each side stays idiomatic).
- **Demo domain:** bank accounts with `transfer(from, to, amount)` — the
  canonical all-or-nothing atomicity showcase.
- **Dependencies:** `rusqlite`, `sqlx`, `tokio` all always-on (no feature gates),
  to keep the experiment simple.

## Crate layout

```
src/
  lib.rs              // crate root; `pub mod sync; pub mod asynchronous;`
                      //   re-exports Error, Account
  error.rs            // Error enum: Sqlite(rusqlite::Error), Sqlx(sqlx::Error),
                      //   AccountNotFound(i64), InsufficientFunds { account, balance, requested }
  model.rs            // Account { id: i64, name: String, balance: i64 }
  sync/
    mod.rs
    database.rs       // SyncDatabase wrapping rusqlite::Connection; open(), migrate()
    transaction.rs    // SyncTransaction: transaction(closure) + begin() RAII guard
    repository.rs     // AccountRepository trait + transfer()
  asynchronous/
    mod.rs
    database.rs       // AsyncDatabase wrapping sqlx SqlitePool; connect(), migrate()
    transaction.rs    // AsyncTransaction: transaction(closure) + begin() guard
    repository.rs     // async AccountRepository trait + transfer()
examples/
  sync_transfer.rs    // successful transfer + a rolled-back over-balance transfer
  async_transfer.rs   // same, #[tokio::main]
tests/
  sync.rs
  async.rs
```

Balances are stored as integer minor units (e.g. cents) to avoid float issues.

## Transaction API — the centerpiece

Both layers expose the same two shapes.

### Closure (primary, recommended)

Sync:

```rust
db.transaction(|tx| {
    tx.debit(from, amount)?;
    tx.credit(to, amount)?;
    Ok(())
})?; // commits on Ok; any Err or panic -> rollback
```

Async:

```rust
db.transaction(|tx| Box::pin(async move {
    tx.debit(from, amount).await?;
    tx.credit(to, amount).await?;
    Ok(())
})).await?;
```

Async closure helper signature (standard working HRTB + boxed-future pattern):

```rust
pub async fn transaction<F, T>(&self, f: F) -> Result<T>
where
    F: for<'c> FnOnce(&'c mut AsyncTransaction<'_>) -> BoxFuture<'c, Result<T>>;
```

### RAII guard (escape hatch)

```rust
let tx = db.begin()?;     // or .begin().await?
tx.debit(from, amount)?;
tx.credit(to, amount)?;
tx.commit()?;             // drop without commit -> rollback
```

Both map onto proven driver semantics: `rusqlite::Transaction` and
`sqlx::Transaction` already roll back on drop and commit explicitly. Native
`async fn` in traits (edition 2024) — no `async-trait` crate.

## Repository operations

The `AccountRepository` trait (sync) / async trait is implemented on the
transaction type so all reads/writes run inside the active transaction:

- `create_account(name, initial_balance) -> Account`
- `get_account(id) -> Account` (errors `AccountNotFound`)
- `balance(id) -> i64`
- `debit(id, amount)` — errors `InsufficientFunds` if `balance < amount`
- `credit(id, amount)`

`transfer(from, to, amount)` is a method on the Database that opens a
transaction and calls `debit` then `credit`.

## Error handling

Single shared `Error` enum in `error.rs` with `From` impls for the two driver
errors. `type Result<T> = std::result::Result<T, Error>`. Domain errors
(`AccountNotFound`, `InsufficientFunds`) returned from a closure trigger
automatic rollback.

## Testing — proving atomicity

For each layer:

1. **Commit on success:** seed A=1000, B=0; `transfer(A, B, 400)`; assert
   A=600, B=400.
2. **Rollback on failure:** seed A=100, B=0; `transfer(A, B, 400)` returns
   `InsufficientFunds`; assert **A=100, B=0 unchanged** (the debit was reverted).
3. **RAII drop rollback:** begin a guard, mutate, drop without commit; assert
   no change persisted.

Examples mirror tests 1 & 2 with printed output. Each test uses an isolated
in-memory or temp-file database.

## Orchestration plan

1. **Foundation (supervisor, on `main`):** `Cargo.toml` deps, `lib.rs`,
   `error.rs`, `model.rs`. Commit. This avoids the two agents contending over
   shared files.
2. **Two parallel subagents, isolated git worktrees** off the foundation commit:
   - Agent A → `src/sync/**`, `examples/sync_transfer.rs`, `tests/sync.rs`
   - Agent B → `src/asynchronous/**`, `examples/async_transfer.rs`,
     `tests/async.rs`
   - File sets are disjoint → conflict-free integration.
3. **Supervisor reviews & integrates:** run `cargo build`, `cargo test`, and both
   examples; fix integration issues; report.

## Out of scope (YAGNI)

- Connection pooling config knobs, migrations framework, multiple tables beyond
  `accounts`, generic query builder, feature-gating the two backends.
