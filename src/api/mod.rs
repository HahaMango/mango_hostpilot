use crate::auth::{
    COOKIE_NAME, Session, auth_middleware, client_ip, cookie_token, csrf_middleware,
};
use crate::errors::AppError;
use crate::state::SharedState;
use argon2::password_hash::phc::PasswordHash;
use argon2::{Argon2, PasswordVerifier};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Extension, Query, Request, State},
    http::{HeaderMap, Method, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::SocketAddr;
use tower_http::compression::CompressionLayer;

pub mod docker;
pub mod ports;
pub mod stream;
pub mod systemd;
pub mod watch;

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct Assets;

#[derive(Debug, Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    username: String,
    csrf: String,
}

pub fn router(state: SharedState) -> Router {
    let api = Router::new()
        .route("/healthz", get(healthz))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/session", get(session_info))
        .route("/api/system/info", get(system_info))
        .route("/api/system/metrics", get(system_metrics))
        .route("/api/system/processes", get(system_processes))
        .merge(systemd::routes())
        .merge(ports::routes())
        .merge(docker::routes())
        .merge(watch::routes())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            csrf_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .layer(middleware::from_fn(sse_headers))
        .layer(middleware::from_fn_with_state(state.clone(), request_log));

    let assets = Router::new()
        .fallback(static_handler)
        .layer(CompressionLayer::new());

    Router::new()
        .merge(api)
        .merge(assets)
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

async fn request_log(State(state): State<SharedState>, req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let audited = path.starts_with("/api/")
        && (method == Method::POST || path == "/api/docker/images/pull/stream");
    if audited {
        let connect = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0);
        let ip = client_ip(req.headers(), connect);
        let user = cookie_token(req.headers())
            .and_then(|token| state.sessions.get(&token))
            .map(|session| session.username)
            .unwrap_or_else(|| "-".to_string());
        tracing::info!("请求 ip={ip} user={user} {method} {path}");
    }
    next.run(req).await
}

async fn sse_headers(req: Request, next: Next) -> Response {
    let mut response = next.run(req).await;
    if response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream"))
    {
        response
            .headers_mut()
            .insert("x-accel-buffering", "no".parse().unwrap());
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
    }
    response
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut response = next.run(req).await;
    let headers = response.headers_mut();
    headers.insert(
        "content-security-policy",
        "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'"
            .parse()
            .unwrap(),
    );
    headers.insert("x-content-type-options", "nosniff".parse().unwrap());
    headers.insert("x-frame-options", "DENY".parse().unwrap());
    headers.insert("referrer-policy", "no-referrer".parse().unwrap());
    response
}

async fn healthz() -> &'static str {
    "ok"
}

fn cookie_header(state: &SharedState, token: &str) -> String {
    let mut cookie = format!(
        "{COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}",
        state.config.session_ttl_hours.max(1) * 3600
    );
    if state.config.cookie_secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn clear_cookie_header(state: &SharedState) -> String {
    let mut cookie = format!("{COOKIE_NAME}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    if state.config.cookie_secure {
        cookie.push_str("; Secure");
    }
    cookie
}

async fn login(
    State(state): State<SharedState>,
    ConnectInfo(connect): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LoginRequest>,
) -> Result<Response, AppError> {
    let ip = client_ip(&headers, Some(connect));
    if let Err(retry) = state.limiter.check(ip) {
        let mut response = AppError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "登录失败次数过多，请稍后再试",
        )
        .into_response();
        response
            .headers_mut()
            .insert("retry-after", retry.to_string().parse().unwrap());
        return Ok(response);
    }

    let password_ok = body.username == state.config.username
        && PasswordHash::new(&state.config.password_hash)
            .map(|hash| {
                Argon2::default()
                    .verify_password(body.password.as_bytes(), &hash)
                    .is_ok()
            })
            .unwrap_or(false);

    if !password_ok {
        tracing::warn!("登录失败 ip={ip} user={}", body.username);
        state.limiter.record_failure(ip);
        return Err(AppError::unauthorized("用户名或口令错误"));
    }

    state.limiter.clear(ip);
    let (token, csrf) = state.sessions.create(&state.config.username);
    let response = Json(LoginResponse {
        username: state.config.username.clone(),
        csrf,
    })
    .into_response();
    let mut response = response;
    response.headers_mut().insert(
        header::SET_COOKIE,
        cookie_header(&state, &token).parse().unwrap(),
    );
    Ok(response)
}

async fn session_info(Extension(session): Extension<Session>) -> Result<Json<Value>, AppError> {
    Ok(Json(json!({
        "username": session.username,
        "csrf": session.csrf,
        "expires_in": session.expires_at.saturating_duration_since(std::time::Instant::now()).as_secs(),
    })))
}

async fn logout(State(state): State<SharedState>, headers: HeaderMap) -> Response {
    if let Some(token) = cookie_token(&headers) {
        state.sessions.remove(&token);
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        clear_cookie_header(&state).parse().unwrap(),
    );
    response
}

async fn system_metrics() -> Json<Value> {
    let before = read_cpu_times();
    tokio::time::sleep(tokio::time::Duration::from_millis(300)).await;
    let after = read_cpu_times();
    let cpu_percent = match (before, after) {
        (Some((t0, i0)), Some((t1, i1))) if t1 > t0 => {
            (1.0 - (i1 - i0) as f64 / (t1 - t0) as f64) * 100.0
        }
        _ => 0.0,
    };

    let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mem_kb = |key: &str| {
        meminfo
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024
    };
    let mem_total = mem_kb("MemTotal:");
    let mem_used = mem_total.saturating_sub(mem_kb("MemAvailable:"));
    let mem_percent = if mem_total > 0 {
        mem_used as f64 / mem_total as f64 * 100.0
    } else {
        0.0
    };

    Json(json!({
        "cpu_percent": cpu_percent,
        "mem_total": mem_total,
        "mem_used": mem_used,
        "mem_percent": mem_percent,
    }))
}

fn read_cpu_times() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let fields: Vec<u64> = text
        .lines()
        .next()?
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    if fields.len() < 5 {
        return None;
    }
    let total: u64 = fields.iter().take(8).sum();
    let idle = fields[3] + fields[4];
    Some((total, idle))
}

#[derive(Debug, Deserialize)]
struct ProcessQuery {
    sort: Option<String>,
    limit: Option<usize>,
    q: Option<String>,
}

struct ProcSample {
    name: String,
    state: String,
    ticks: u64,
    rss_kb: u64,
}

async fn system_processes(Query(query): Query<ProcessQuery>) -> Json<Value> {
    let before = read_processes();
    let total_before = read_cpu_times().map(|(t, _)| t);
    tokio::time::sleep(tokio::time::Duration::from_millis(300)).await;
    let after = read_processes();
    let total_after = read_cpu_times().map(|(t, _)| t);
    let total_delta = match (total_before, total_after) {
        (Some(a), Some(b)) if b > a => b - a,
        _ => 0,
    };

    let by_mem = query.sort.as_deref() == Some("mem");
    let keyword = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let mut rows: Vec<(u32, &ProcSample, f64)> = after
        .iter()
        .filter(|(pid, proc)| match keyword.as_deref() {
            None => true,
            Some(k) if k.chars().all(|c| c.is_ascii_digit()) => pid.to_string() == k,
            Some(k) => proc.name.to_lowercase().contains(k),
        })
        .map(|(pid, proc)| {
            let cpu = match before.get(pid) {
                Some(prev) if total_delta > 0 && proc.ticks >= prev.ticks => {
                    (proc.ticks - prev.ticks) as f64 / total_delta as f64 * 100.0
                }
                _ => 0.0,
            };
            (*pid, proc, cpu)
        })
        .collect();
    rows.sort_by(|a, b| {
        if by_mem {
            b.1.rss_kb.cmp(&a.1.rss_kb)
        } else {
            b.2.partial_cmp(&a.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.1.rss_kb.cmp(&a.1.rss_kb))
        }
    });
    rows.truncate(query.limit.unwrap_or(50).clamp(1, 200));

    let processes: Vec<Value> = rows
        .iter()
        .map(|(pid, proc, cpu)| {
            json!({
                "pid": pid,
                "name": proc.name,
                "state": proc.state,
                "cpu_percent": cpu,
                "rss_bytes": proc.rss_kb * 1024,
            })
        })
        .collect();

    Json(json!({
        "sort": if by_mem { "mem" } else { "cpu" },
        "processes": processes,
    }))
}

fn read_processes() -> std::collections::HashMap<u32, ProcSample> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Default::default();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            read_process(pid).map(|sample| (pid, sample))
        })
        .collect()
}

fn read_process(pid: u32) -> Option<ProcSample> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?.to_string();
    let fields: Vec<&str> = stat.get(close + 1..)?.split_whitespace().collect();
    let state = fields.first()?.to_string();
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;

    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let rss_kb = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0);

    Some(ProcSample {
        name,
        state,
        ticks,
        rss_kb,
    })
}

async fn system_info(State(state): State<SharedState>) -> Json<Value> {
    let hostname = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let os = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| "Linux".to_string());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let uptime_seconds = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;

    let docker = state.docker_status().await;

    Json(json!({
        "hostname": hostname,
        "os": os,
        "kernel": kernel,
        "uptime_seconds": uptime_seconds,
        "systemd": {
            "available": state.systemd.available(),
            "version_major": state.systemd.major(),
        },
        "docker": {
            "available": docker.available,
            "version": docker.version,
            "error": docker.error,
        },
    }))
}

fn content_type_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn asset_response(path: &str) -> Option<Response> {
    let file = Assets::get(path)?;
    let body = match file.data {
        std::borrow::Cow::Borrowed(bytes) => axum::body::Bytes::from_static(bytes),
        std::borrow::Cow::Owned(bytes) => axum::body::Bytes::from(bytes),
    };
    let mut response = body.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        content_type_for(path).parse().unwrap(),
    );
    if path.starts_with("assets/") {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            "public, max-age=31536000, immutable".parse().unwrap(),
        );
    }
    Some(response)
}

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return AppError::not_found("接口不存在").into_response();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    if let Some(response) = asset_response(path) {
        return response;
    }
    if let Some(response) = asset_response("index.html") {
        return response;
    }
    (
        StatusCode::NOT_FOUND,
        "前端资源未构建，请先运行 npm run build",
    )
        .into_response()
}
