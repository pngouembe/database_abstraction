# Database trait abstraction (sync + async)

## Goal

Introduce a level of abstraction over the synchronous and asynchronous
persistence layers so the backend implementation can be swapped. Today the
concrete structs `sync::SyncDatabase` (rusqlite) and
`asynchronous::AsyncDatabase` (sqlx) own the whole surface as inherent methods.
We add **trait** abstractions that those concrete types implement, so an
alternative backend (another SQL engine, an in-memory mock for tests, …) can be
dropped in by implementing the same trait.

## Naming

| Concept                | Sync module            | Async module            |
| ---------------------- | ---------------------- | ----------------------- |
| Persistence trait      | `SyncDatabase` (trait) | `AsyncDatabase` (trait) |
| Concrete implementation| `SqliteSyncDatabase`   | `SqliteAsyncDatabase`   |
| Business-logic trait   | `AccountService`       | `AccountService`        |
| Transaction guard      | `SyncTransaction`      | `AsyncTransaction`      |
| Repository trait        | `AccountRepository`    | `AccountRepository`     |

The `*Database` names become the **traits** (the swappable abstraction). The
existing concrete structs are **renamed** to `SqliteSyncDatabase` (sync) and
`SqliteAsyncDatabase` (async) — distinct names so both can be referenced
unambiguously even if re-exported together.

## Architecture

Two layers per side:

1. **Persistence trait** — the swap point. Exposes only the transaction
   lifecycle primitives (`transaction`, `begin`) plus an associated transaction
   type that carries the `AccountRepository` capability. Constructors
   (`open`/`connect`/`*_in_memory`) and `migrate` stay **inherent** on the
   concrete struct because their signatures are genuinely backend-specific
   (file path vs. connection URL, engine-specific DDL).

2. **Business-logic trait** — `AccountService`. Sits on top of the persistence
   trait and provides `transfer` as a **default method** implemented in terms of
   `transaction`. A blanket impl (`impl<T: SyncDatabase> AccountService for T {}`)
   grants it to every backend automatically, with no per-backend duplication.

### Sync side (`src/sync/`)

New file `persistence.rs`:

```rust
pub trait SyncDatabase {
    type Transaction<'a>: AccountRepository
    where
        Self: 'a;

    fn transaction<T, F>(&mut self, f: F) -> Result<T>
    where
        F: FnOnce(&Self::Transaction<'_>) -> Result<T>;

    fn begin(&mut self) -> Result<Self::Transaction<'_>>;
}
```

New file `service.rs`:

```rust
pub trait AccountService: SyncDatabase {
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

`database.rs`: rename `SyncDatabase` struct → `SqliteSyncDatabase`. Keep `open`,
`open_in_memory`, `migrate` as inherent methods. Move the existing
`transaction`/`begin` bodies into `impl SyncDatabase for SqliteSyncDatabase`
with `type Transaction<'a> = SyncTransaction<'a>`. Delete the inherent `transfer`
(now provided by `AccountService`).

### Async side (`src/asynchronous/`)

Mirrors the sync side using `async fn` in traits (already used by
`AccountRepository`, with `#[allow(async_fn_in_trait)]`) and the existing
`BoxFut` higher-ranked closure bound.

New file `persistence.rs`:

```rust
#[allow(async_fn_in_trait)]
pub trait AsyncDatabase {
    type Transaction<'c>: AccountRepository;

    async fn transaction<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a, 'c> FnOnce(&'a mut Self::Transaction<'c>) -> BoxFut<'a, T>;

    async fn begin(&self) -> Result<Self::Transaction<'static>>;
}
```

New file `service.rs`: `AccountService: AsyncDatabase` with `transfer` as an
async default method (`Box::pin(async move { … })`), plus
`impl<T: AsyncDatabase> AccountService for T {}`.

`database.rs`: rename `AsyncDatabase` struct → `SqliteAsyncDatabase`; keep
`connect`, `connect_in_memory`, `migrate` inherent; move `transaction`/`begin`
into the trait impl with `type Transaction<'c> = AsyncTransaction<'c>`; delete
inherent `transfer`.

### Type-system risk (async)

The async trait combines three features at once: `async fn` in traits, a
generic associated type (`Transaction<'c>`), and that GAT appearing under a
higher-ranked `for<'c>` closure bound. This is at the edge of what the compiler
handles cleanly. If it does not compile, the fallback is to **drop the GAT
lifetime** on the async side and fix the transaction to `'static`
(`type Transaction: AccountRepository` where the guard is `AsyncTransaction<'static>`),
which the pool-backed `sqlx` transaction already satisfies — `begin` already
returns `AsyncTransaction<'static>`. This fallback will be taken only if needed,
and the change will be flagged.

## Module exports

`src/sync/mod.rs` and `src/asynchronous/mod.rs` add:

```rust
mod persistence;
mod service;

pub use persistence::SyncDatabase;         // resp. AsyncDatabase
pub use service::AccountService;
pub use database::SqliteSyncDatabase;      // resp. SqliteAsyncDatabase
```

## Call-site impact

Four files reference the renamed structs and `transfer`:
`tests/sync.rs`, `tests/async.rs`, `examples/sync_transfer.rs`,
`examples/async_transfer.rs`. Each needs:

- `SyncDatabase`/`AsyncDatabase` → `SqliteSyncDatabase`/`SqliteAsyncDatabase`
  in `use` and constructor calls.
- A new import of the `AccountService` trait so `db.transfer(...)` resolves (a
  default method is only callable when its trait is in scope).

## Testing

The existing `tests/sync.rs` and `tests/async.rs` already exercise
`transfer` (success and insufficient-funds) and the repository operations.
After the refactor they must still pass unchanged in behavior (only imports and
the type name change). Additionally, we confirm the abstraction is real by
having the tests call `transfer` **through the `AccountService` trait** against
the concrete SQLite type — which is exactly what importing the trait
and calling `db.transfer(...)` does. No new backend (mock) is introduced in this
change; the traits simply make one possible.

## Out of scope

- A second concrete backend or mock implementation (the traits enable it; we do
  not build one here).
- Putting `migrate` or constructors on the traits.
- Any change to `AccountRepository`, `Account`, or `Error`.
