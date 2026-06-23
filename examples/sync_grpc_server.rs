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
