-- Local development initialization script for PostgreSQL 16+ (native, no Docker).
-- Run as a PostgreSQL superuser, for example:
--   psql -U postgres -v vault_password="'<choose-local-password>'" -f deployment/postgres/init-dev.sql

\if :{?vault_password}
\else
  \echo 'ERROR: pass -v vault_password='\''your-local-password'\'''
  \quit 1
\endif

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'vault') THEN
    CREATE ROLE vault WITH LOGIN;
  END IF;
END
$$;

ALTER ROLE vault WITH PASSWORD :'vault_password';

SELECT 'CREATE DATABASE vault OWNER vault'
WHERE NOT EXISTS (SELECT 1 FROM pg_database WHERE datname = 'vault')\gexec

GRANT ALL PRIVILEGES ON DATABASE vault TO vault;
