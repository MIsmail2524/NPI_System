use std::net::SocketAddr;

use anyhow::{Context, Result};

/// Runtime configuration, read from the environment (see `.env.example`).
#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: SocketAddr,
    pub database_url: String,
    pub db_max_connections: u32,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let bind_addr = env_or("RETAILOS_BIND_ADDR", "127.0.0.1:8080")
            .parse()
            .context("RETAILOS_BIND_ADDR must be host:port")?;
        let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL is required")?;
        let db_max_connections = env_or("RETAILOS_DB_MAX_CONNECTIONS", "10")
            .parse()
            .context("RETAILOS_DB_MAX_CONNECTIONS must be a positive integer")?;
        Ok(Self {
            bind_addr,
            database_url,
            db_max_connections,
        })
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_owned())
}
