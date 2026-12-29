# Local Development (Phase 1)

Vault runs natively without Docker.

## Prerequisites

- Rust stable (`1.88+`) with `rustfmt` and `clippy` (configured via `rust-toolchain.toml`).
- Node.js 22+ and npm for `web/`.
- Optional for Phase 1, required in later phases:
  - PostgreSQL 16+ — see [deployment/postgres/README.md](../deployment/postgres/README.md).
  - etcd v3.5+ — see [deployment/etcd/README.md](../deployment/etcd/README.md).

Protobuf compilation uses pure-Rust `protox`; no external `protoc` installation is needed.

## Build, Lint, and Test

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Web frontend:

```bash
cd web
npm ci
npm run lint
npm test
npm run build
```

## Run Local Health Check

Start a Vault node:

```bash
VAULT_NODE_ID=node-1 VAULT_GRPC_ADDR=127.0.0.1:50051 cargo run -p vault-node
```

In another terminal, probe both `grpc.health.v1.Health` and `vault.v1.NodeHealthService`:

```bash
cargo run -p vault-cli -- health --endpoint http://127.0.0.1:50051
```

See [deployment/configuration/node.example.env](../deployment/configuration/node.example.env) for all supported environment variables.
