# Local etcd Setup (Native)

Vault uses etcd for cluster coordination and membership state (and Patroni DCS in Phase 6).

No Docker is required. Install `etcd` and `etcdctl` (v3.5+) natively:

- **Ubuntu / Debian / WSL:** `sudo apt update && sudo apt install -y etcd-server etcd-client` (or download official release tarballs from https://github.com/etcd-io/etcd/releases)
- **macOS (Homebrew):** `brew install etcd`

## Run Single-Node Dev Instance

```bash
mkdir -p ./data/etcd/vault-dev-1
etcd --config-file deployment/etcd/etcd.dev.yaml
```

## Verify Health

```bash
ETCDCTL_API=3 etcdctl --endpoints=http://127.0.0.1:2379 endpoint health
```

Configure `vault-node` via:

```bash
export VAULT_ETCD_ENDPOINTS="http://127.0.0.1:2379"
```

Note: Local `data/` directories must not be committed to Git.
