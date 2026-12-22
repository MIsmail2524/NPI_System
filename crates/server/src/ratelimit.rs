//! Per-address limit on sign-in and code endpoints. Account lockout stops
//! guessing one password; this stops one address trying many accounts
//! (password spraying) and stops anyone locking staff out on purpose.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::AppState;
use crate::error::ApiError;

/// Fixed one-minute windows per key.
pub struct RateLimiter {
    per_minute: u32,
    hits: Mutex<HashMap<String, (Instant, u32)>>,
}

impl RateLimiter {
    pub fn new(per_minute: u32) -> Self {
        Self {
            per_minute,
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// True if this request is allowed.
    pub fn allow(&self, key: &str) -> bool {
        let now = Instant::now();
        let window = Duration::from_secs(60);
        let Ok(mut hits) = self.hits.lock() else {
            return true;
        };
        if hits.len() > 50_000 {
            hits.retain(|_, (start, _)| now.duration_since(*start) < window);
        }
        let entry = hits.entry(key.to_owned()).or_insert((now, 0));
        if now.duration_since(entry.0) >= window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        entry.1 <= self.per_minute
    }
}

/// The caller's address. Behind our own proxy (Caddy appends the real client
/// address last) the rightmost X-Forwarded-For entry is used; otherwise the
/// connection's address. Anything earlier in the header is client-supplied
/// and ignored.
fn client_key(state: &AppState, req: &Request) -> String {
    if state.trust_proxy
        && let Some(ip) = req
            .headers()
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .map(str::trim)
            .filter(|v| !v.is_empty())
    {
        return ip.to_owned();
    }
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_else(|| "unknown".into())
}

pub async fn limit_auth(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let key = client_key(&state, &req);
    if !state.auth_limit.allow(&key) {
        tracing::warn!(client = %key, path = %req.uri().path(), "sign-in rate limit hit");
        return ApiError::TooManyRequests.into_response();
    }
    next.run(req).await
}

/// Looser limit for the shop website's server (product sync, orders,
/// status checks).
pub async fn limit_site(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let key = client_key(&state, &req);
    if !state.site_limit.allow(&key) {
        tracing::warn!(client = %key, "website rate limit hit");
        return ApiError::TooManyRequests.into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_per_key() {
        let l = RateLimiter::new(3);
        assert!(l.allow("a") && l.allow("a") && l.allow("a"));
        assert!(!l.allow("a"));
        assert!(l.allow("b"));
    }
}
