# gRPC Server Examples Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add two runnable example gRPC servers (sync `rusqlite` + async `sqlx`) exposing the account operations over gRPC with server reflection enabled, plus a `justfile` to run them and launch a browser-based gRPC tester (grpcui) in Docker.

**Architecture:** A single `proto/bank.proto` is compiled in `build.rs` (via `tonic-prost-build`, using a vendored `protoc`) into `OUT_DIR`, with a file-descriptor set emitted for reflection. A shared `examples/bank_common.rs` module holds the generated types, the descriptor bytes, and the `Error → tonic::Status` / `Account → proto::Account` mappers. Each server binary implements the generated `AccountService` gRPC trait over its backend: the sync server wraps `SqliteSyncDatabase` in `Arc<Mutex<…>>` and offloads each blocking call to `tokio::task::spawn_blocking`; the async server wraps `Arc<SqliteAsyncDatabase>` and awaits directly. Both register the reflection service alongside the account service.

**Tech Stack:** Rust (edition 2024), tonic 0.14, prost 0.14, tonic-prost 0.14, tonic-reflection 0.14, tonic-prost-build + protoc-bin-vendored (build), tokio, rusqlite, sqlx, just, Docker (fullstorydev/grpcui).

## Global Constraints

- No changes to `src/` — servers consume the existing `sync` and `asynchronous` modules unchanged.
- gRPC crates are `[dev-dependencies]`; `tonic-prost-build` and `protoc-bin-vendored` are `[build-dependencies]`. The library gains no new runtime dependencies.
- tonic/prost/tonic-prost/tonic-reflection pinned to the **0.14** line; prost/tonic-prost to **0.14**.
- No system `protoc` is assumed — `build.rs` points prost at the vendored binary via the `PROTOC` env var.
- proto package name is `bank`; gRPC service is `bank.AccountService`.
- Default listen address `127.0.0.1:50051` (override via env `BANK_ADDR`). Default DB files: `bank-sync.db`, `bank-async.db` (override via first CLI arg).
- The generated descriptor is included as `bank_descriptor` and registered with the v1 reflection service.
- Verification is compile-driven (`cargo build --examples`) plus a documented manual smoke test; automated gRPC tests are out of scope (per spec).

---

### Task 1: Dependencies, proto contract, and codegen build script

Sets up the protobuf contract and the build-time codegen so later tasks have generated types to implement against. Folds in the `.gitignore` and Cargo wiring this codegen needs.

**Files:**
- Modify: `Cargo.toml` (add dev-dependencies, build-dependencies)
- Create: `proto/bank.proto`
- Create: `build.rs`
- Modify: `.gitignore` (ignore the example DB files)

**Interfaces:**
- Produces (in `OUT_DIR`, consumed by Task 2/3 via macros):
  - `tonic::include_proto!("bank")` → module `bank` containing:
    - structs `Account { id: i64, name: String, balance: i64 }`, `CreateAccountRequest { name: String, initial_balance: i64 }`, `GetAccountRequest { id: i64 }`, `GetBalanceRequest { id: i64 }`, `GetBalanceResponse { balance: i64 }`, `TransferRequest { from: i64, to: i64, amount: i64 }`, `TransferResponse {}`
    - `account_service_server::AccountService` (the trait to implement) and `account_service_server::AccountServiceServer<T>` (the service wrapper)
  - `tonic::include_file_descriptor_set!("bank_descriptor")` → `&'static [u8]` descriptor bytes for reflection.

- [ ] **Step 1: Add the proto contract**

Create `proto/bank.proto`:

```proto
syntax = "proto3";

package bank;

service AccountService {
  rpc CreateAccount(CreateAccountRequest) returns (Account);
  rpc GetAccount(GetAccountRequest)       returns (Account);
  rpc GetBalance(GetBalanceRequest)       returns (GetBalanceResponse);
  rpc Transfer(TransferRequest)           returns (TransferResponse);
}

message Account {
  int64  id      = 1;
  string name    = 2;
  int64  balance = 3;
}

message CreateAccountRequest {
  string name            = 1;
  int64  initial_balance = 2;
}

message GetAccountRequest  { int64 id = 1; }

message GetBalanceRequest  { int64 id = 1; }

message GetBalanceResponse { int64 balance = 1; }

message TransferRequest {
  int64 from   = 1;
  int64 to     = 2;
  int64 amount = 3;
}

message TransferResponse {}
```

- [ ] **Step 2: Add dependencies to `Cargo.toml`**

Append these sections to `Cargo.toml` (the `[dev-dependencies]` already contains `tempfile = "3"` — add to it, don't duplicate the header):

```toml
[dev-dependencies]
tempfile = "3"
tonic = "0.14"
tonic-prost = "0.14"
tonic-reflection = "0.14"
prost = "0.14"

[build-dependencies]
tonic-prost-build = "0.14"
protoc-bin-vendored = "3"
```

- [ ] **Step 3: Add the build script**

Create `build.rs`:

```rust
//! Compiles `proto/bank.proto` for the example gRPC servers.
//!
//! Uses a vendored `protoc` so no system protobuf compiler is required, and
//! emits a file-descriptor set so the servers can expose gRPC reflection.

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Point prost at the vendored protoc binary (no system install needed).
    let protoc = protoc_bin_vendored::protoc_bin_path()?;
    // SAFETY: single-threaded build script, set before any codegen runs.
    unsafe {
        std::env::set_var("PROTOC", protoc);
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR")?);

    tonic_prost_build::configure()
        .build_client(false)
        .file_descriptor_set_path(out_dir.join("bank_descriptor.bin"))
        .compile_protos(&["proto/bank.proto"], &["proto"])?;

    println!("cargo:rerun-if-changed=proto/bank.proto");
    Ok(())
}
```

- [ ] **Step 4: Ignore example database files**

Add to `.gitignore` (append at end):

```gitignore
# Example gRPC server databases
/bank-sync.db
/bank-async.db
/bank-sync.db-*
/bank-async.db-*
```

- [ ] **Step 5: Verify codegen compiles**

Run: `cargo build 2>&1 | tail -20`
Expected: Builds successfully. `build.rs` downloads/uses the vendored protoc and generates the descriptor + Rust code in `OUT_DIR` (the generated code is not referenced yet, so only the build script runs). No errors about missing `protoc`.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock proto/bank.proto build.rs .gitignore
git commit -m "Add bank.proto contract and tonic codegen build script"
```

---

### Task 2: Shared example module + sync gRPC server

Implements the shared gRPC plumbing and the synchronous server. The shared module is created here (the sync server is its first consumer) and reused by Task 3.

**Files:**
- Create: `examples/bank_common.rs`
- Create: `examples/sync_grpc_server.rs`

**Interfaces:**
- Consumes from Task 1: the generated `bank` module + `bank_descriptor` descriptor set.
- Produces (the shared module, included via `#[path = "bank_common.rs"] mod common;` in each server):
  - `common::proto` — re-export of the generated `bank` module.
  - `common::proto::FILE_DESCRIPTOR_SET: &'static [u8]`
  - `common::to_status(err: database_wrapper::Error) -> tonic::Status`
  - `common::proto_account(a: database_wrapper::Account) -> common::proto::Account`

- [ ] **Step 1: Create the shared module**

Create `examples/bank_common.rs`:

```rust
//! Shared gRPC plumbing for the bank example servers.
//!
//! Holds the generated protobuf types, the reflection descriptor, and the
//! conversions between the library's domain types/errors and their gRPC
//! representations. Included by each server with
//! `#[path = "bank_common.rs"] mod common;`.

#![allow(dead_code)] // each binary uses a subset of these helpers

use database_wrapper::{Account, Error};
use tonic::Status;

pub mod proto {
    tonic::include_proto!("bank");

    /// Encoded file-descriptor set, registered with the reflection service.
    pub const FILE_DESCRIPTOR_SET: &[u8] = tonic::include_file_descriptor_set!("bank_descriptor");
}

/// Maps a library [`Error`] to an appropriate gRPC [`Status`].
pub fn to_status(err: Error) -> Status {
    let message = err.to_string();
    match err {
        Error::AccountNotFound(_) => Status::not_found(message),
        Error::InsufficientFunds { .. } => Status::failed_precondition(message),
        // Driver errors (Sqlite/Sqlx) are server-side faults.
        _ => Status::internal(message),
    }
}

/// Converts a domain [`Account`] into its protobuf representation.
pub fn proto_account(account: Account) -> proto::Account {
    proto::Account {
        id: account.id,
        name: account.name,
        balance: account.balance,
    }
}
```

- [ ] **Step 2: Create the sync server**

Create `examples/sync_grpc_server.rs`:

```rust
//! Synchronous gRPC bank server, backed by `rusqlite` via [`SqliteSyncDatabase`].
//!
//! The sync backend holds a single connection and needs `&mut self`, so it
//! lives behind an `Arc<Mutex<…>>`. Each RPC offloads its blocking SQLite work
//! to `tokio::task::spawn_blocking`, keeping the tonic reactor unblocked.
//!
//! Run with: `cargo run --example sync_grpc_server -- [db-path]`
//! (defaults: db `bank-sync.db`, address `127.0.0.1:50051`, override addr with
//! the `BANK_ADDR` env var). Reflection is enabled; test with `just ui`.

#[path = "bank_common.rs"]
mod common;

use std::sync::{Arc, Mutex};

use common::proto::account_service_server::{
    AccountService as BankService, AccountServiceServer,
};
use common::{proto, proto_account, to_status};
use database_wrapper::sync::{AccountRepository, AccountService, SqliteSyncDatabase, SyncDatabase};
use tonic::transport::Server;
use tonic::{Request, Response, Status};

#[derive(Clone)]
struct SyncBank {
    db: Arc<Mutex<SqliteSyncDatabase>>,
}

#[tonic::async_trait]
impl BankService for SyncBank {
    async fn create_account(
        &self,
        request: Request<proto::CreateAccountRequest>,
    ) -> Result<Response<proto::Account>, Status> {
        let req = request.into_inner();
        let db = Arc::clone(&self.db);
        let account = tokio::task::spawn_blocking(move || {
            let mut db = db.lock().expect("db mutex poisoned");
            db.transaction(|tx| tx.create_account(&req.name, req.initial_balance))
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?
        .map_err(to_status)?;
        Ok(Response::new(proto_account(account)))
    }

    async fn get_account(
        &self,
        request: Request<proto::GetAccountRequest>,
    ) -> Result<Response<proto::Account>, Status> {
        let id = request.into_inner().id;
        let db = Arc::clone(&self.db);
        let account = tokio::task::spawn_blocking(move || {
            let mut db = db.lock().expect("db mutex poisoned");
            db.transaction(|tx| tx.get_account(id))
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?
        .map_err(to_status)?;
        Ok(Response::new(proto_account(account)))
    }

    async fn get_balance(
        &self,
        request: Request<proto::GetBalanceRequest>,
    ) -> Result<Response<proto::GetBalanceResponse>, Status> {
        let id = request.into_inner().id;
        let db = Arc::clone(&self.db);
        let balance = tokio::task::spawn_blocking(move || {
            let mut db = db.lock().expect("db mutex poisoned");
            db.transaction(|tx| tx.balance(id))
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?
        .map_err(to_status)?;
        Ok(Response::new(proto::GetBalanceResponse { balance }))
    }

    async fn transfer(
        &self,
        request: Request<proto::TransferRequest>,
    ) -> Result<Response<proto::TransferResponse>, Status> {
        let req = request.into_inner();
        let db = Arc::clone(&self.db);
        tokio::task::spawn_blocking(move || {
            let mut db = db.lock().expect("db mutex poisoned");
            db.transfer(req.from, req.to, req.amount)
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))?
        .map_err(to_status)?;
        Ok(Response::new(proto::TransferResponse {}))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_path = std::env::args().nth(1).unwrap_or_else(|| "bank-sync.db".to_string());
    let addr = std::env::var("BANK_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:50051".to_string())
        .parse()?;

    let db = SqliteSyncDatabase::open(&db_path)?;
    db.migrate()?;
    let service = SyncBank {
        db: Arc::new(Mutex::new(db)),
    };

    let reflection = tonic_reflection::server::Builder::configure()
        .register_encoded_file_descriptor_set(proto::FILE_DESCRIPTOR_SET)
        .build_v1()?;

    println!("sync gRPC server listening on {addr} (db: {db_path})");

    Server::builder()
        .add_service(AccountServiceServer::new(service))
        .add_service(reflection)
        .serve(addr)
        .await?;

    Ok(())
}
```

- [ ] **Step 3: Verify it compiles**

Run: `cargo build --example sync_grpc_server 2>&1 | tail -25`
Expected: Builds successfully.

Note: if the compiler reports that the generated trait does not use `#[async_trait]` (tonic emitting native `async fn` in traits), remove the `#[tonic::async_trait]` attribute above the `impl BankService` block and rebuild. The method signatures stay identical.

- [ ] **Step 4: Smoke-test the server starts and serves reflection**

Start it in the background, confirm the listening log, then stop it:

```bash
rm -f bank-sync.db
cargo run --example sync_grpc_server >/tmp/sync_grpc.log 2>&1 &
SRV=$!
sleep 3
cat /tmp/sync_grpc.log
kill $SRV
```

Expected: `/tmp/sync_grpc.log` contains `sync gRPC server listening on 127.0.0.1:50051 (db: bank-sync.db)` and no panic/error. (Full request testing happens via `just ui` in Task 4.)

- [ ] **Step 5: Commit**

```bash
git add examples/bank_common.rs examples/sync_grpc_server.rs
git commit -m "Add sync gRPC bank server example with reflection"
```

---

### Task 3: Async gRPC server

Implements the asynchronous server over `SqliteAsyncDatabase`, reusing the shared module from Task 2.

**Files:**
- Create: `examples/async_grpc_server.rs`

**Interfaces:**
- Consumes from Task 2: `common::proto`, `common::proto::FILE_DESCRIPTOR_SET`, `common::to_status`, `common::proto_account`.

- [ ] **Step 1: Create the async server**

Create `examples/async_grpc_server.rs`:

```rust
//! Asynchronous gRPC bank server, backed by `sqlx` via [`SqliteAsyncDatabase`].
//!
//! The async backend wraps a connection pool and is already shareable, so it
//! lives behind a plain `Arc` and each RPC awaits the database directly.
//!
//! Run with: `cargo run --example async_grpc_server -- [db-path]`
//! (defaults: db `bank-async.db`, address `127.0.0.1:50051`, override addr with
//! the `BANK_ADDR` env var). Reflection is enabled; test with `just ui`.

#[path = "bank_common.rs"]
mod common;

use std::sync::Arc;

use common::proto::account_service_server::{
    AccountService as BankService, AccountServiceServer,
};
use common::{proto, proto_account, to_status};
use database_wrapper::asynchronous::{
    AccountRepository, AccountService, AsyncDatabase, SqliteAsyncDatabase,
};
use tonic::transport::Server;
use tonic::{Request, Response, Status};

#[derive(Clone)]
struct AsyncBank {
    db: Arc<SqliteAsyncDatabase>,
}

#[tonic::async_trait]
impl BankService for AsyncBank {
    async fn create_account(
        &self,
        request: Request<proto::CreateAccountRequest>,
    ) -> Result<Response<proto::Account>, Status> {
        let req = request.into_inner();
        let account = self
            .db
            .transaction(async |tx| tx.create_account(&req.name, req.initial_balance).await)
            .await
            .map_err(to_status)?;
        Ok(Response::new(proto_account(account)))
    }

    async fn get_account(
        &self,
        request: Request<proto::GetAccountRequest>,
    ) -> Result<Response<proto::Account>, Status> {
        let id = request.into_inner().id;
        let account = self
            .db
            .transaction(async |tx| tx.get_account(id).await)
            .await
            .map_err(to_status)?;
        Ok(Response::new(proto_account(account)))
    }

    async fn get_balance(
        &self,
        request: Request<proto::GetBalanceRequest>,
    ) -> Result<Response<proto::GetBalanceResponse>, Status> {
        let id = request.into_inner().id;
        let balance = self
            .db
            .transaction(async |tx| tx.balance(id).await)
            .await
            .map_err(to_status)?;
        Ok(Response::new(proto::GetBalanceResponse { balance }))
    }

    async fn transfer(
        &self,
        request: Request<proto::TransferRequest>,
    ) -> Result<Response<proto::TransferResponse>, Status> {
        let req = request.into_inner();
        self.db
            .transfer(req.from, req.to, req.amount)
            .await
            .map_err(to_status)?;
        Ok(Response::new(proto::TransferResponse {}))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_path = std::env::args().nth(1).unwrap_or_else(|| "bank-async.db".to_string());
    let addr = std::env::var("BANK_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:50051".to_string())
        .parse()?;

    // sqlx needs a connection URL; create the file if missing.
    let url = format!("sqlite://{db_path}?mode=rwc");
    let db = SqliteAsyncDatabase::connect(&url).await?;
    db.migrate().await?;
    let service = AsyncBank { db: Arc::new(db) };

    let reflection = tonic_reflection::server::Builder::configure()
        .register_encoded_file_descriptor_set(proto::FILE_DESCRIPTOR_SET)
        .build_v1()?;

    println!("async gRPC server listening on {addr} (db: {db_path})");

    Server::builder()
        .add_service(AccountServiceServer::new(service))
        .add_service(reflection)
        .serve(addr)
        .await?;

    Ok(())
}
```

- [ ] **Step 2: Verify it compiles**

Run: `cargo build --example async_grpc_server 2>&1 | tail -25`
Expected: Builds successfully. (If `#[tonic::async_trait]` was removed in Task 2 for native async-fn traits, remove it here too.)

- [ ] **Step 3: Smoke-test the server starts**

```bash
rm -f bank-async.db
cargo run --example async_grpc_server >/tmp/async_grpc.log 2>&1 &
SRV=$!
sleep 3
cat /tmp/async_grpc.log
kill $SRV
```

Expected: log contains `async gRPC server listening on 127.0.0.1:50051 (db: bank-async.db)` and no panic/error.

- [ ] **Step 4: Commit**

```bash
git add examples/async_grpc_server.rs
git commit -m "Add async gRPC bank server example with reflection"
```

---

### Task 4: justfile (run + grpcui web tester)

Adds the one-line commands to run each server and to launch the grpcui web tester in Docker, plus end-to-end manual verification.

**Files:**
- Create: `justfile`

- [ ] **Step 1: Create the justfile**

Create `justfile`:

```just
# Bank gRPC example servers.
#
# Run a server in one terminal, then `just ui` in another and open the printed
# URL to drive it from your browser (via gRPC reflection — no .proto upload).

# Default listen address for the servers (override: BANK_ADDR=… just run-sync).
addr := env_var_or_default("BANK_ADDR", "127.0.0.1:50051")

# List available recipes.
default:
    @just --list

# Build both example servers.
build:
    cargo build --example sync_grpc_server --example async_grpc_server

# Run the synchronous (rusqlite) server. Extra args go to the binary (e.g. db path).
run-sync *args:
    cargo run --example sync_grpc_server -- {{args}}

# Run the asynchronous (sqlx) server. Extra args go to the binary (e.g. db path).
run-async *args:
    cargo run --example async_grpc_server -- {{args}}

# Launch the grpcui web tester in Docker against a running server.
# Usage: just ui [port] [target]   e.g. `just ui 8080 127.0.0.1:50051`
# Then open http://localhost:<port>. Uses host networking (Linux) so the
# container can reach the server on localhost.
ui port="8080" target="127.0.0.1:50051":
    @echo "grpcui → open http://localhost:{{port}} (target {{target}})"
    docker run --rm --network host fullstorydev/grpcui \
        -plaintext -bind 0.0.0.0 -port {{port}} {{target}}
```

- [ ] **Step 2: Verify recipes parse**

Run: `just --list`
Expected: lists `build`, `default`, `run-async`, `run-sync`, `ui` with their doc comments. No parse errors.

- [ ] **Step 3: Verify the build recipe**

Run: `just build`
Expected: both examples compile successfully.

- [ ] **Step 4: End-to-end manual smoke test (sync)**

In terminal A:

```bash
rm -f bank-sync.db
just run-sync
```

In terminal B:

```bash
just ui
```

Then open `http://localhost:8080` and, using the `bank.AccountService` service:
1. `CreateAccount` `{"name":"Alice","initial_balance":1000}` → returns an `Account` with `id` and `balance: 1000`.
2. `CreateAccount` `{"name":"Bob","initial_balance":0}` → returns Bob's `Account`.
3. `Transfer` `{"from":<alice id>,"to":<bob id>,"amount":400}` → succeeds (empty response).
4. `GetBalance` `{"id":<alice id>}` → `600`; `{"id":<bob id>}` → `400`.
5. `Transfer` `{"from":<alice id>,"to":<bob id>,"amount":10000}` → fails with code `FailedPrecondition` and an "insufficient funds" message.
6. `GetAccount` `{"id":99}` → fails with code `NotFound`.

Expected: all of the above behave as described. Stop both processes (`Ctrl-C`) when done.

- [ ] **Step 5: Commit**

```bash
git add justfile
git commit -m "Add justfile to run gRPC servers and launch grpcui tester"
```

---

## Notes for the implementer

- **tonic 0.14 prost split:** the runtime codec lives in `tonic-prost` and the build-time codegen in `tonic-prost-build` (both pinned `0.14`). The build script calls `tonic_prost_build::configure()`, not `tonic_build`.
- **`async_trait`:** the plan assumes the generated service trait uses `#[async_trait]` (tonic's long-standing pattern). If a build error indicates the generated trait uses native `async fn`, remove the `#[tonic::async_trait]` attribute from the `impl` blocks — nothing else changes.
- **Name collision:** the generated gRPC trait `account_service_server::AccountService` is aliased to `BankService` so it does not clash with the library's `AccountService` (the `transfer` extension trait), which must stay in scope for `db.transfer(...)`.
- **grpcui on non-Linux:** `--network host` is Linux-only. On macOS/Windows, replace it with `-p {{port}}:{{port}}` and target `host.docker.internal:50051`. The user is on Linux, so the recipe uses host networking.
