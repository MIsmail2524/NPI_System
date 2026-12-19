#!/bin/sh
# First start of the database container only: create the owner role that
# runs migrations and the API. It is NOT a superuser, so row-level security
# applies to it (see crates/server/tests/prod_roles.rs).
set -eu
psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname postgres <<SQL
CREATE ROLE npi_owner LOGIN PASSWORD '${NPI_OWNER_DB_PASSWORD}' NOSUPERUSER CREATEROLE NOBYPASSRLS;
CREATE DATABASE npi OWNER npi_owner;
SQL
psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname npi <<SQL
ALTER SCHEMA public OWNER TO npi_owner;
SQL
