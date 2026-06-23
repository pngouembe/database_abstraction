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
