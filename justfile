# Bank gRPC example servers.
#
# Run a server in one terminal, then `just ui` in another and open the printed
# URL to drive it from your browser (via gRPC reflection — no .proto upload).
#
# The servers listen on 127.0.0.1:50051 by default; override with the
# BANK_ADDR env var (e.g. `BANK_ADDR=0.0.0.0:50051 just run-sync`).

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
# container can reach the server on localhost. The `examples` file is mounted
# and preloaded into the UI's Examples tab (export format from grpcui itself).
ui port="8080" target="127.0.0.1:50051" examples="examples/resources/history.json":
    @echo "grpcui → open http://localhost:{{port}} (target {{target}}, examples {{examples}})"
    docker run --rm --network host \
        -v "{{justfile_directory()}}/{{examples}}:/examples.json:ro" \
        fullstorydev/grpcui \
        -plaintext -bind 0.0.0.0 -port {{port}} \
        -examples /examples.json {{target}}
