//! Shared gRPC plumbing for the bank example servers.
//!
//! Holds the generated protobuf types, the reflection descriptor, and the
//! conversions between the library's domain types/errors and their gRPC
//! representations. Included by each server with
//! `#[path = "common/mod.rs"] mod common;`. It lives in a subdirectory so
//! Cargo does not treat it as a standalone example target (which would require
//! its own `main`).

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
