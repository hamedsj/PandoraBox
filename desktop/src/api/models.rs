//! Serde models mirroring the Go backend JSON (internal/storage/models.go and
//! the API handlers). Bodies/raw are base64 strings (Go marshals []byte as
//! base64); headers/tags are JSON *strings* (double-encoded). Helpers below
//! decode them on demand so the UI code stays simple.

use base64::Engine;
use serde::Deserialize;

fn b64_decode(s: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(s.as_bytes())
        .unwrap_or_default()
}

/// Parse a Go `json.Marshal(http.Header)` object (`{"Key":["v1","v2"]}`) into a
/// flat, sorted list of `(name, value)` pairs for display.
pub fn parse_headers(json_str: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if json_str.trim().is_empty() || json_str == "null" {
        return out;
    }
    if let Ok(map) = serde_json::from_str::<std::collections::BTreeMap<String, Vec<String>>>(json_str) {
        for (k, vals) in map {
            for v in vals {
                out.push((k.clone(), v));
            }
        }
    }
    out
}

/// Parse a Go JSON tags array string (`["a","b"]`) into a Vec.
pub fn parse_tags(json_str: &str) -> Vec<String> {
    if json_str.trim().is_empty() || json_str == "null" {
        return Vec::new();
    }
    serde_json::from_str::<Vec<String>>(json_str).unwrap_or_default()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Request {
    pub id: i64,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub scheme: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub headers: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub timestamp: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub response: Option<Response>,
}

impl Request {
    pub fn body_bytes(&self) -> Vec<u8> {
        self.body.as_deref().map(b64_decode).unwrap_or_default()
    }
    pub fn raw_bytes(&self) -> Vec<u8> {
        self.raw.as_deref().map(b64_decode).unwrap_or_default()
    }
    pub fn header_pairs(&self) -> Vec<(String, String)> {
        parse_headers(&self.headers)
    }
    pub fn tag_list(&self) -> Vec<String> {
        parse_tags(&self.tags)
    }
    /// Full path including query string.
    pub fn full_path(&self) -> String {
        if self.query.is_empty() {
            self.path.clone()
        } else {
            format!("{}?{}", self.path, self.query)
        }
    }
    pub fn is_websocket(&self) -> bool {
        self.tag_list().iter().any(|t| t == "websocket")
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Response {
    pub id: i64,
    #[serde(default)]
    pub request_id: i64,
    #[serde(default)]
    pub status_code: i32,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub proto: String,
    #[serde(default)]
    pub headers: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub duration_ms: i64,
    #[serde(default)]
    pub size_bytes: i64,
    #[serde(default)]
    pub timestamp: String,
}

impl Response {
    pub fn body_bytes(&self) -> Vec<u8> {
        self.body.as_deref().map(b64_decode).unwrap_or_default()
    }
    pub fn raw_bytes(&self) -> Vec<u8> {
        self.raw.as_deref().map(b64_decode).unwrap_or_default()
    }
    pub fn header_pairs(&self) -> Vec<(String, String)> {
        parse_headers(&self.headers)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProxyStatus {
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub intercept_enabled: bool,
    #[serde(default)]
    pub request_count: i64,
    #[serde(default)]
    pub queue_length: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RequestList {
    #[serde(default)]
    pub requests: Vec<Request>,
    #[serde(default)]
    pub total: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct InterceptEntry {
    pub id: i64,
    #[serde(default)]
    pub request_id: i64,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub request: Option<Request>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Replay {
    pub id: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub request: Option<Request>,
    #[serde(default)]
    pub response: Option<Response>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WsFrame {
    pub id: i64,
    #[serde(default)]
    pub session_id: i64,
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub opcode: i32,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub length: i64,
    #[serde(default)]
    pub timestamp: String,
}

impl WsFrame {
    pub fn payload_bytes(&self) -> Vec<u8> {
        self.payload.as_deref().map(b64_decode).unwrap_or_default()
    }
}

// ── Project config (GET/PUT /project) ────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub struct ScopeRule {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub pattern_type: String, // exact | contains | wildcard | regex
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub struct ScopeConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub include_rules: Vec<ScopeRule>,
    #[serde(default)]
    pub exclude_rules: Vec<ScopeRule>,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub struct MatchReplaceRule {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub target: String, // req-url | req-header | req-body | res-header | res-body
    #[serde(default)]
    pub is_regex: bool,
    #[serde(default)]
    pub r#match: String,
    #[serde(default)]
    pub replace: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProxyConfig {
    #[serde(default)]
    pub port: i32,
    #[serde(default)]
    pub intercept_enabled: bool,
    #[serde(default)]
    pub upstream_url: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProjectInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub is_temp: bool,
    #[serde(default)]
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub scope: ScopeConfig,
    #[serde(default)]
    pub match_replace: Vec<MatchReplaceRule>,
}
