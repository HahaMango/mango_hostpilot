use crate::errors::AppError;
use crate::state::SharedState;
use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::Response,
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

pub const COOKIE_NAME: &str = "hostpilot_session";
const MAX_FAILURES: u32 = 5;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Session {
    pub username: String,
    pub csrf: String,
    pub expires_at: Instant,
}

pub struct SessionStore {
    inner: Mutex<HashMap<String, Session>>,
    ttl: Duration,
}

impl SessionStore {
    pub fn new(ttl: Duration) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            ttl,
        }
    }

    pub fn create(&self, username: &str) -> (String, String) {
        let mut rand_bytes = [0u8; 32];
        getrandom::fill(&mut rand_bytes).expect("系统随机数不可用");
        let token = to_hex(&rand_bytes);
        let mut csrf_bytes = [0u8; 16];
        getrandom::fill(&mut csrf_bytes).expect("系统随机数不可用");
        let csrf = to_hex(&csrf_bytes);
        let session = Session {
            username: username.to_string(),
            csrf: csrf.clone(),
            expires_at: Instant::now() + self.ttl,
        };
        self.inner.lock().unwrap().insert(token.clone(), session);
        (token, csrf)
    }

    pub fn get(&self, token: &str) -> Option<Session> {
        let mut map = self.inner.lock().unwrap();
        match map.get(token) {
            Some(session) if session.expires_at > Instant::now() => Some(session.clone()),
            Some(_) => {
                map.remove(token);
                None
            }
            None => None,
        }
    }

    pub fn remove(&self, token: &str) {
        self.inner.lock().unwrap().remove(token);
    }

    pub fn purge_expired(&self) {
        let now = Instant::now();
        self.inner
            .lock()
            .unwrap()
            .retain(|_, session| session.expires_at > now);
    }
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

struct Attempts {
    failures: u32,
    window_start: Instant,
    locked_until: Option<Instant>,
}

pub struct LoginLimiter {
    inner: Mutex<HashMap<IpAddr, Attempts>>,
}

impl LoginLimiter {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    /// 返回 Ok 表示允许尝试；Err(秒数) 表示仍在锁定期。
    pub fn check(&self, ip: IpAddr) -> Result<(), u64> {
        let now = Instant::now();
        let map = self.inner.lock().unwrap();
        if let Some(entry) = map.get(&ip)
            && let Some(until) = entry.locked_until
            && until > now
        {
            return Err((until - now).as_secs().max(1));
        }
        Ok(())
    }

    pub fn record_failure(&self, ip: IpAddr) {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap();
        map.retain(|_, a| {
            now.duration_since(a.window_start) <= WINDOW
                || a.locked_until.is_some_and(|until| until > now)
        });
        let entry = map.entry(ip).or_insert(Attempts {
            failures: 0,
            window_start: now,
            locked_until: None,
        });
        if now.duration_since(entry.window_start) > WINDOW {
            entry.failures = 0;
            entry.window_start = now;
            entry.locked_until = None;
        }
        entry.failures += 1;
        if entry.failures >= MAX_FAILURES {
            entry.locked_until = Some(now + WINDOW);
            entry.failures = 0;
            entry.window_start = now;
        }
    }

    pub fn clear(&self, ip: IpAddr) {
        self.inner.lock().unwrap().remove(&ip);
    }
}

pub fn cookie_token(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    for part in cookies.split(';') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix(&format!("{COOKIE_NAME}=")) {
            return Some(value.to_string());
        }
    }
    None
}

pub fn client_ip(headers: &HeaderMap, connect: Option<SocketAddr>) -> IpAddr {
    if let Some(forwarded) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        && let Some(first) = forwarded.split(',').next()
        && let Ok(ip) = first.trim().parse::<IpAddr>()
    {
        return ip;
    }
    connect
        .map(|addr| addr.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

pub async fn auth_middleware(
    State(state): State<SharedState>,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let path = req.uri().path().to_string();
    let public = path == "/healthz" || path == "/api/login" || !path.starts_with("/api/");
    if public {
        return Ok(next.run(req).await);
    }
    let token =
        cookie_token(req.headers()).ok_or_else(|| AppError::unauthorized("未登录或会话已过期"))?;
    let session = state
        .sessions
        .get(&token)
        .ok_or_else(|| AppError::unauthorized("未登录或会话已过期"))?;
    req.extensions_mut().insert(session);
    Ok(next.run(req).await)
}

pub async fn csrf_middleware(req: Request, next: Next) -> Result<Response, AppError> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let needs_check = path.starts_with("/api/")
        && path != "/api/login"
        && method != axum::http::Method::GET
        && method != axum::http::Method::HEAD
        && method != axum::http::Method::OPTIONS;
    if !needs_check {
        return Ok(next.run(req).await);
    }
    let session = req
        .extensions()
        .get::<Session>()
        .cloned()
        .ok_or_else(|| AppError::unauthorized("未登录或会话已过期"))?;
    let provided = req
        .headers()
        .get("x-csrf-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let ok: bool = provided.as_bytes().ct_eq(session.csrf.as_bytes()).into();
    if !ok {
        return Err(AppError::new(
            StatusCode::FORBIDDEN,
            "csrf_failed",
            "CSRF 令牌缺失或不匹配",
        ));
    }
    Ok(next.run(req).await)
}

pub fn spawn_session_cleanup(state: SharedState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(300));
        loop {
            ticker.tick().await;
            state.sessions.purge_expired();
        }
    });
}
