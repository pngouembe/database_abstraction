# gRPC Server Examples (sync + async)

**Date:** 2026-06-24
**Status:** Approved (design)

## Goal

Add two runnable example gRPC servers that expose the existing account
operations over the network, so the database wrapper can be exercised with real
gRPC requests instead of in-process calls. One server is backed by the
synchronous `rusqlite` interface, the other by the asynchronous `sqlx`
interface. Server reflection is enabled on both to make ad-hoc testing easy
(no need to hand the client a `.proto`).

A `justfile` provides one-line commands to run each server and to launch a
browser-based gRPC tester (grpcui) in Docker.

## Non-goals

- No authentication, TLS, pagination, or streaming RPCs.
- No changes to the library's public API (`src/`). The servers consume the
  existing `sync` and `asynchronous` modules as-is.
- Not a production deployment artifact; these are examples.

## Stack

- **tonic** — gRPC server framework (async, tokio/hyper based).
- **prost** — protobuf message codegen.
- **tonic-build** — compiles `.proto` in `build.rs` (build-dependency).
- **tonic-reflection** — serves the v1 reflection service.

tonic/prost/tonic-reflection are `[dev-dependencies]` (examples only);
tonic-build is a `[build-dependencies]`. The library crate itself gains no new
runtime dependencies.

## Proto contract

`proto/bank.proto`, package `bank`:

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

message GetAccountRequest   { int64 id = 1; }
message GetBalanceRequest   { int64 id = 1; }
message GetBalanceResponse  { int64 balance = 1; }

message TransferRequest {
  int64 from   = 1;
  int64 to     = 2;
  int64 amount = 3;
}

message TransferResponse {}
```

The RPC set maps directly onto `AccountRepository` (`create_account`,
`get_account`, `balance`) and `AccountService::transfer`.

## Build

`build.rs` invokes `tonic_build::configure()`:

- Compiles `proto/bank.proto` into `OUT_DIR`.
- Emits a file-descriptor set to `OUT_DIR/bank_descriptor.bin`
  (`.file_descriptor_set_path(...)`), required for reflection.

Each example pulls in the generated code with `tonic::include_proto!("bank")`
and the descriptor with `tonic::include_file_descriptor_set!(...)`.

## Servers

Both binaries live in `examples/`, share the generated `bank` module, and
register two services on the same `tonic::transport::Server`: the account
service and the reflection service (built from the descriptor set).

Common configuration (read at startup):

- **DB path** — first CLI arg, else env, else a default file.
  - sync: `bank-sync.db`
  - async: `bank-async.db`
- **Listen address** — env `BANK_ADDR`, default `127.0.0.1:50051`.

On startup each server opens (creating if absent) its SQLite file, runs
`migrate()`, then serves until terminated.

### `examples/sync_grpc_server.rs`

- State: `Arc<Mutex<SqliteSyncDatabase>>` (`std::sync::Mutex`). The sync backend
  is a single connection requiring `&mut self`; the mutex serializes access.
- Each handler runs the blocking `rusqlite` work inside
  `tokio::task::spawn_blocking`, moving a cloned `Arc` into the closure and
  locking the mutex there. This keeps the tokio reactor unblocked — the
  production-correct shape. The `rusqlite::Connection` is `Send`, so the guarded
  database moves into the blocking task cleanly.
- `spawn_blocking` join errors map to `Status::internal`.

### `examples/async_grpc_server.rs`

- State: `Arc<SqliteAsyncDatabase>` (its `sqlx` pool is already shareable; no
  outer mutex needed).
- Handlers `.await` the async database/service methods directly.

### Handler logic

| RPC           | Implementation                                                        |
|---------------|-----------------------------------------------------------------------|
| CreateAccount | `transaction(|tx| tx.create_account(name, initial_balance))`          |
| GetAccount    | `transaction(|tx| tx.get_account(id))`                                |
| GetBalance    | `transaction(|tx| tx.balance(id))`                                    |
| Transfer      | `service.transfer(from, to, amount)`                                  |

## Error mapping

A single helper converts `database_wrapper::Error` to `tonic::Status`:

| `Error` variant                  | `tonic::Status`        |
|----------------------------------|------------------------|
| `AccountNotFound`                | `not_found`            |
| `InsufficientFunds`              | `failed_precondition`  |
| `Sqlite` / `Sqlx` (driver)       | `internal`             |

The `Status` message carries the `Error`'s `Display` text.

## justfile

Recipes (target/port parameterized where useful):

- `just run-sync [args]` → `cargo run --example sync_grpc_server -- {{args}}`
- `just run-async [args]` → `cargo run --example async_grpc_server -- {{args}}`
- `just build` → `cargo build --examples`
- `just ui [port] [target]` → launches grpcui in Docker:

  ```sh
  docker run --rm --network host fullstorydev/grpcui \
    -plaintext -port {{port}} {{target}}
  ```

  Defaults: `port=8080`, `target=127.0.0.1:50051`. `--network host` (Linux)
  lets the container reach the server on `localhost` and exposes the UI on the
  host at `http://localhost:{{port}}`. grpcui uses server reflection, so no
  `.proto` upload is needed.

## Testing the servers

Manual / demo flow (documented in the example doc-comments and/or a short
README section):

1. `just run-async` (or `just run-sync`) in one terminal.
2. `just ui` in another, then open `http://localhost:8080`.
3. In the web UI, pick `bank.AccountService`, call `CreateAccount`, then
   `Transfer`, then `GetBalance` to confirm balances; trigger an over-budget
   `Transfer` to see a `FAILED_PRECONDITION` error.

Automated coverage is out of scope for this change (examples are
compile-checked via `cargo build --examples`; the existing unit/integration
tests already cover the database logic).

## Risks / notes

- grpcui `--network host` is Linux-specific; the user is on Linux, so this is
  acceptable. (On macOS one would publish a port and use
  `host.docker.internal`.)
- File-backed SQLite means data persists across restarts; deleting the `.db`
  file resets state.
