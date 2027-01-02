use crate::auth::{
    COOKIE_NAME, Session, auth_middleware, client_ip, cookie_token, csrf_middleware,
};
use crate::errors::AppError;
use crate::sampler::{ProcessRow, read_cmdline};
use crate::state::SharedState;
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

pub mod acme;
pub mod config;
pub mod docker;
pub mod nginx;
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

#[derive(Debug, Deserialize)]
struct ChangePasswordRequest {
    new_password: String,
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
        .route("/api/account/password", post(change_password))
        .route("/api/logout", post(logout))
        .route("/api/session", get(session_info))
        .route("/api/system/info", get(system_info))
        .route("/api/system/metrics", get(system_metrics))
        .route("/api/system/processes", get(system_processes))
        .merge(config::routes())
        .merge(acme::routes())
        .merge(systemd::routes())
        .merge(ports::routes())
        .merge(docker::routes())
        .merge(nginx::routes())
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

fn cookie_header(token: &str, max_age_secs: u64, cookie_secure: bool) -> String {
    let mut cookie =
        format!("{COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age_secs}");
    if cookie_secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn clear_cookie_header(cookie_secure: bool) -> String {
    let mut cookie = format!("{COOKIE_NAME}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    if cookie_secure {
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

    let _password_operation = state.password_operations.read().await;
    let password_hash = state.password_hash.read().await.clone();
    let LoginRequest { username, password } = body;
    let password_ok = username == state.config.username
        && tokio::task::spawn_blocking(move || {
            bcrypt::verify(&password, &password_hash).unwrap_or(false)
        })
        .await
        .unwrap_or(false);

    if !password_ok {
        tracing::warn!("登录失败 ip={ip} user={username}");
        state.limiter.record_failure(ip);
        return Err(AppError::unauthorized("用户名或口令错误"));
    }

    state.limiter.clear(ip);
    let (token, csrf, ttl) = state.sessions.create(&state.config.username);
    let cookie_secure = *state.cookie_secure.read().await;
    let response = Json(LoginResponse {
        username: state.config.username.clone(),
        csrf,
    })
    .into_response();
    let mut response = response;
    response.headers_mut().insert(
        header::SET_COOKIE,
        cookie_header(&token, ttl.as_secs(), cookie_secure)
            .parse()
            .unwrap(),
    );
    Ok(response)
}

async fn change_password(
    State(state): State<SharedState>,
    Json(body): Json<ChangePasswordRequest>,
) -> Result<Response, AppError> {
    if body.new_password.chars().count() < 8 {
        return Err(AppError::bad_request("新口令至少需要 8 个字符"));
    }

    let _password_operation = state.password_operations.write().await;
    let new_password = body.new_password;
    let new_hash =
        tokio::task::spawn_blocking(move || bcrypt::hash(new_password, bcrypt::DEFAULT_COST))
            .await
            .map_err(|_| AppError::internal("新口令处理失败"))?
            .map_err(|_| AppError::bad_request("新口令无法处理"))?;

    let _config_write = state.config_write_lock.lock().await;
    let path = state.config_path.clone();
    let hash_for_write = new_hash.clone();
    tokio::task::spawn_blocking(move || crate::config::write_password_hash(&path, &hash_for_write))
        .await
        .map_err(|_| AppError::internal("配置文件写入失败"))?
        .map_err(|error| AppError::internal("配置文件写入失败").with_detail(error))?;

    *state.password_hash.write().await = new_hash;
    state.sessions.clear();

    let cookie_secure = *state.cookie_secure.read().await;
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        clear_cookie_header(cookie_secure).parse().unwrap(),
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
    let cookie_secure = *state.cookie_secure.read().await;
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        clear_cookie_header(cookie_secure).parse().unwrap(),
    );
    response
}

async fn system_metrics(State(state): State<SharedState>) -> Json<Value> {
    let cpu_percent = state.sampler.cpu_percent().await;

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

#[derive(Debug, Deserialize)]
struct ProcessQuery {
    sort: Option<String>,
    limit: Option<usize>,
    q: Option<String>,
}

async fn system_processes(
    State(state): State<SharedState>,
    Query(query): Query<ProcessQuery>,
) -> Json<Value> {
    state.sampler.demand_processes();
    let by_mem = query.sort.as_deref() == Some("mem");
    let sort_name = if by_mem { "mem" } else { "cpu" };
    let Ok(snapshot) = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        state.sampler.wait_for_processes(),
    )
    .await
    else {
        return Json(json!({
            "sort": sort_name,
            "ready": false,
            "cpu_ready": false,
            "processes": [],
        }));
    };
    let cpu_ready = snapshot.cpu_ready;
    let snapshot = snapshot.rows;
    let keyword = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let limit = query.limit.unwrap_or(30).clamp(1, 200);
    let processes = tokio::task::spawn_blocking(move || {
        let mut rows: Vec<&ProcessRow> = snapshot
            .iter()
            .filter(|proc| match keyword.as_deref() {
                None => true,
                Some(k) if k.chars().all(|c| c.is_ascii_digit()) => proc.pid.to_string() == k,
                Some(k) => {
                    proc.name.to_lowercase().contains(k)
                        || read_cmdline(proc.pid).to_lowercase().contains(k)
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            if by_mem {
                b.rss_kb.cmp(&a.rss_kb)
            } else {
                b.cpu_percent
                    .partial_cmp(&a.cpu_percent)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.rss_kb.cmp(&a.rss_kb))
            }
        });
        rows.truncate(limit);
        rows.iter()
            .map(|proc| {
                json!({
                    "pid": proc.pid,
                    "name": proc.name,
                    "cmdline": read_cmdline(proc.pid),
                    "state": proc.state,
                    "cpu_percent": proc.cpu_percent,
                    "rss_bytes": proc.rss_kb * 1024,
                })
            })
            .collect::<Vec<Value>>()
    })
    .await
    .unwrap_or_default();

    Json(json!({
        "sort": sort_name,
        "ready": true,
        "cpu_ready": cpu_ready,
        "processes": processes,
    }))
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
    let nginx_path = state.nginx_config_path.read().await.clone();
    let nginx_available = tokio::fs::metadata(nginx_path)
        .await
        .is_ok_and(|metadata| metadata.is_file());
    let acme_path = state.acme_path.read().await.clone();
    let acme_available = tokio::task::spawn_blocking(move || crate::acme::is_available(&acme_path))
        .await
        .unwrap_or(false);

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
        "nginx": {
            "available": nginx_available,
        },
        "acme": {
            "available": acme_available,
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
