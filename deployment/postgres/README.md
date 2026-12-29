# Local PostgreSQL Setup (Native)

Vault uses PostgreSQL as its authoritative metadata database (introduced in Phase 4; HA with Patroni is configured in Phase 6).

No Docker is required. Install PostgreSQL 16+ natively using your OS package manager:

- **Ubuntu / Debian / WSL:** `sudo apt update && sudo apt install -y postgresql postgresql-client`
- **macOS (Homebrew):** `brew install postgresql@16`
- **Windows:** Official PostgreSQL 16+ installer or `winget install PostgreSQL.PostgreSQL.16`

## Initialize the Development Database

1. Start PostgreSQL (e.g., `sudo service postgresql start` on Ubuntu/WSL).
2. Create the `vault` role and database:

   ```bash
   sudo -u postgres psql \
     -v vault_password="'replace-with-local-password'" \
     -f deployment/postgres/init-dev.sql
   ```

3. Verify readiness:

   ```bash
   pg_isready -h 127.0.0.1 -p 5432 -d vault -U vault
   ```

4. Configure `vault-node` via environment variable:

   ```bash
   export VAULT_POSTGRES_URL="postgres://vault:<password>@127.0.0.1:5432/vault"
   ```

Do not commit real passwords or `.env` files to Git.
