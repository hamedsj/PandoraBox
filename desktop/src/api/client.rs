//! Blocking REST client for the Go backend. Cloneable + Send/Sync (reqwest's
//! client is internally refcounted), so UI actions spawn short worker threads
//! that call these methods and post results back into shared state.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::models::*;

#[derive(Clone)]
pub struct ApiClient {
    base: String,
    http: reqwest::blocking::Client,
}

pub type ApiResult<T> = Result<T, String>;

impl ApiClient {
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            base: base.into(),
            http: reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("build http client"),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api{}", self.base, path)
    }

    fn get_json<T: DeserializeOwned>(&self, path: &str) -> ApiResult<T> {
        self.http
            .get(self.url(path))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json::<T>()
            .map_err(|e| e.to_string())
    }

    fn send_json<T: DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
    ) -> ApiResult<T> {
        let mut req = self.http.request(method, self.url(path));
        if let Some(b) = body {
            req = req.json(b);
        }
        req.send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json::<T>()
            .map_err(|e| e.to_string())
    }

    // ── Proxy ────────────────────────────────────────────────────────────
    pub fn proxy_status(&self) -> ApiResult<ProxyStatus> {
        self.get_json("/proxy/status")
    }
    pub fn proxy_start(&self) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, "/proxy/start", None)
    }
    pub fn proxy_stop(&self) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, "/proxy/stop", None)
    }
    pub fn set_intercept_enabled(&self, enabled: bool) -> ApiResult<Value> {
        self.send_json(
            reqwest::Method::PUT,
            "/proxy/config",
            Some(&json!({ "intercept_enabled": enabled })),
        )
    }

    // ── Traffic ──────────────────────────────────────────────────────────
    pub fn list_requests(
        &self,
        host: &str,
        method: &str,
        search: &str,
        limit: i64,
        offset: i64,
    ) -> ApiResult<RequestList> {
        let mut q: Vec<(String, String)> = vec![
            ("limit".into(), limit.to_string()),
            ("offset".into(), offset.to_string()),
        ];
        if !host.is_empty() {
            q.push(("host".into(), host.to_string()));
        }
        if !method.is_empty() {
            q.push(("method".into(), method.to_string()));
        }
        if !search.is_empty() {
            q.push(("search".into(), search.to_string()));
        }
        let qs: String = q
            .iter()
            .map(|(k, v)| format!("{k}={}", urlencode(v)))
            .collect::<Vec<_>>()
            .join("&");
        self.get_json(&format!("/requests?{qs}"))
    }

    pub fn get_request(&self, id: i64) -> ApiResult<Request> {
        self.get_json(&format!("/requests/{id}"))
    }
    pub fn delete_request(&self, id: i64) -> ApiResult<Value> {
        self.send_json(reqwest::Method::DELETE, &format!("/requests/{id}"), None)
    }
    pub fn clear_requests(&self) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, "/requests/clear", None)
    }
    pub fn ws_frames(&self, id: i64) -> ApiResult<Value> {
        self.get_json(&format!("/requests/{id}/ws-frames"))
    }

    // ── Intercept ────────────────────────────────────────────────────────
    pub fn intercept_queue(&self) -> ApiResult<Value> {
        self.get_json("/intercept/queue")
    }
    pub fn intercept_forward(&self, id: i64) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, &format!("/intercept/forward/{id}"), None)
    }
    pub fn intercept_drop(&self, id: i64) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, &format!("/intercept/drop/{id}"), None)
    }
    pub fn intercept_forward_all(&self) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, "/intercept/forward-all", None)
    }
    pub fn intercept_drop_all(&self) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, "/intercept/drop-all", None)
    }
    pub fn intercept_modify(&self, id: i64, raw_b64: &str) -> ApiResult<Value> {
        self.send_json(
            reqwest::Method::POST,
            &format!("/intercept/modify/{id}"),
            Some(&json!({ "raw": raw_b64 })),
        )
    }

    // ── Replay ───────────────────────────────────────────────────────────
    pub fn replay(&self, raw: &str, host: &str, scheme: &str, port: u16) -> ApiResult<Replay> {
        self.send_json(
            reqwest::Method::POST,
            "/replay",
            Some(&json!({ "raw": raw, "host": host, "scheme": scheme, "port": port })),
        )
    }

    // ── Scope / Project ──────────────────────────────────────────────────
    pub fn get_project(&self) -> ApiResult<Value> {
        self.get_json("/project")
    }
    pub fn update_project(&self, body: &Value) -> ApiResult<Value> {
        self.send_json(reqwest::Method::PUT, "/project", Some(body))
    }

    // ── Converter ────────────────────────────────────────────────────────
    pub fn converter_transform(&self, algorithm: &str, input: &str) -> ApiResult<Value> {
        self.send_json(
            reqwest::Method::POST,
            "/converter/transform",
            Some(&json!({ "algorithm": algorithm, "input": input })),
        )
    }
    pub fn get_converter(&self) -> ApiResult<Value> {
        self.get_json("/converter")
    }

    // ── Generic escape hatches for less-structured endpoints ─────────────
    pub fn get_value(&self, path: &str) -> ApiResult<Value> {
        self.get_json(path)
    }
    pub fn post_value(&self, path: &str, body: &Value) -> ApiResult<Value> {
        self.send_json(reqwest::Method::POST, path, Some(body))
    }
    pub fn put_value(&self, path: &str, body: &Value) -> ApiResult<Value> {
        self.send_json(reqwest::Method::PUT, path, Some(body))
    }
    pub fn delete_value(&self, path: &str) -> ApiResult<Value> {
        self.send_json(reqwest::Method::DELETE, path, None)
    }
}

/// Minimal percent-encoding for query values (space, &, =, ?, #, +).
fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
