use retailos_core::CoreError;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error(transparent)]
    Rule(#[from] CoreError),
    #[error("local database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("data format: {0}")]
    Json(#[from] serde_json::Error),
    #[error("network: {0}")]
    Network(#[from] reqwest::Error),
    /// Server answered with an error status.
    /// The server's own words when it gave them (e.g. "a quotation that is
    /// billed cannot become open"), otherwise the status and code.
    #[error("{}", .message.clone().unwrap_or_else(|| format!("server error {}: {}", .status, .code)))]
    Server {
        status: u16,
        code: String,
        message: Option<String>,
    },
    #[error("not logged in")]
    NotLoggedIn,
    #[error("{0}")]
    Invalid(String),
    #[error("local data is corrupt: {0}")]
    Corrupt(String),
}

impl ClientError {
    /// True when retrying later may succeed (offline, server down).
    pub fn is_transient(&self) -> bool {
        match self {
            ClientError::Network(_) => true,
            ClientError::Server { status, .. } => *status >= 500,
            _ => false,
        }
    }
}

pub type ClientResult<T> = Result<T, ClientError>;
