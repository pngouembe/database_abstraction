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
