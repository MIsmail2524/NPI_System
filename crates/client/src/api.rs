//! HTTP client for the RetailOS API. Keeps tokens in memory and refreshes once
//! on an expired access token.

use std::sync::Mutex;
use std::time::Duration;

use reqwest::{Method, StatusCode};
use retailos_core::sync::{PullResponse, PushItem, PushResponse};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::error::{ClientError, ClientResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    pub user: SessionUser,
    pub device: SessionDevice,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub id: Uuid,
    pub name: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDevice {
    pub id: Uuid,
    pub bill_prefix: String,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
    #[serde(default)]
    message: Option<String>,
}

pub struct Api {
    base: String,
    http: reqwest::Client,
    session: Mutex<Option<Session>>,
}

impl Api {
    pub fn new(base_url: &str) -> ClientResult<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            base: base_url.trim_end_matches('/').to_owned(),
            http,
            session: Mutex::new(None),
        })
    }

    pub fn session(&self) -> Option<Session> {
        self.session.lock().ok().and_then(|s| s.clone())
    }

    fn set_session(&self, session: Option<Session>) {
        if let Ok(mut slot) = self.session.lock() {
            *slot = session;
        }
    }

    async fn error_from(response: reqwest::Response) -> ClientError {
        let status = response.status().as_u16();
        let (code, message) = response
            .json::<ErrorBody>()
            .await
            .map(|b| (b.error, b.message.filter(|m| !m.trim().is_empty())))
            .unwrap_or_else(|_| ("unknown".into(), None));
        ClientError::Server {
            status,
            code,
            message,
        }
    }

    pub async fn login(
        &self,
        shop_code: &str,
        phone: &str,
        password: &str,
        device_id: Uuid,
        device_name: &str,
    ) -> ClientResult<Session> {
        let response = self
            .http
            .post(format!("{}/v1/auth/login", self.base))
            .json(&json!({
                "shop_code": shop_code,
                "phone": phone,
                "password": password,
                "device_id": device_id,
                "device_name": device_name,
            }))
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(Self::error_from(response).await);
        }
        let session: Session = response.json().await?;
        self.set_session(Some(session.clone()));
        Ok(session)
    }

    async fn refresh(&self) -> ClientResult<()> {
        let refresh_token = self
            .session()
            .ok_or(ClientError::NotLoggedIn)?
            .refresh_token;
        let response = self
            .http
            .post(format!("{}/v1/auth/refresh", self.base))
            .json(&json!({ "refresh_token": refresh_token }))
            .send()
            .await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.set_session(None);
            return Err(ClientError::NotLoggedIn);
        }
        if !response.status().is_success() {
            return Err(Self::error_from(response).await);
        }
        self.set_session(Some(response.json().await?));
        Ok(())
    }

    pub async fn logout(&self) -> ClientResult<()> {
        if self.session().is_some() {
            // Best effort: the local session is dropped either way.
            let _ = self
                .authed::<serde_json::Value>(Method::POST, "/v1/auth/logout", None)
                .await;
        }
        self.set_session(None);
        Ok(())
    }

    async fn send(
        &self,
        method: &Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> ClientResult<reqwest::Response> {
        let token = self.session().ok_or(ClientError::NotLoggedIn)?.access_token;
        let mut request = self
            .http
            .request(method.clone(), format!("{}{path}", self.base))
            .bearer_auth(token);
        if let Some(body) = body {
            request = request.json(body);
        }
        Ok(request.send().await?)
    }

    async fn authed<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> ClientResult<T> {
        let mut response = self.send(&method, path, body.as_ref()).await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.refresh().await?;
            response = self.send(&method, path, body.as_ref()).await?;
        }
        if !response.status().is_success() {
            return Err(Self::error_from(response).await);
        }
        if response.status() == StatusCode::NO_CONTENT {
            return Ok(serde_json::from_value(serde_json::Value::Null)?);
        }
        Ok(response.json().await?)
    }

    pub async fn get_json(&self, path: &str) -> ClientResult<serde_json::Value> {
        self.authed(Method::GET, path, None).await
    }

    pub async fn put_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> ClientResult<serde_json::Value> {
        self.authed(Method::PUT, path, Some(body)).await
    }

    /// Authenticated call to an online-only endpoint.
    pub async fn request_json(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> ClientResult<serde_json::Value> {
        self.authed(method, path, body).await
    }

    pub async fn push(&self, items: &[PushItem]) -> ClientResult<PushResponse> {
        self.authed(
            Method::POST,
            "/v1/sync/push",
            Some(json!({ "mutations": items })),
        )
        .await
    }

    pub async fn pull(&self, since: i64) -> ClientResult<PullResponse> {
        self.authed(Method::GET, &format!("/v1/sync/pull?since={since}"), None)
            .await
    }
}
