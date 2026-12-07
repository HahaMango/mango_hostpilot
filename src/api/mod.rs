use crate::auth::spawn_session_cleanup;
use crate::auth::{
    COOKIE_NAME, Session, auth_middleware, client_ip, cookie_token, csrf_middleware,
};
use crate::errors::AppError;
use crate::state::SharedState;
use argon2::password_hash::phc::PasswordHash;
use argon2::{Argon2, PasswordVerifier};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Extension, Request, State},
    http::{HeaderMap, StatusCode, Uri, header},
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
pub mod stream;
pub mod systemd;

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
        .merge(systemd::routes())
        .merge(docker::routes())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            csrf_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .layer(middleware::from_fn(sse_headers));

    let assets = Router::new()
        .fallback(static_handler)
        .layer(CompressionLayer::new());

    Router::new()
        .merge(api)
        .merge(assets)
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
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

pub fn start_cleanup(state: SharedState) {
    spawn_session_cleanup(state);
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

    let (docker_version, docker_available, docker_error) = match state.docker.as_ref() {
        Some(docker) => match crate::docker::version(docker).await {
            Ok(value) => value,
            Err(err) => (String::new(), false, Some(err.message)),
        },
        None => (
            String::new(),
            false,
            state
                .docker_error
                .clone()
                .or_else(|| Some("Docker daemon 不可用".to_string())),
        ),
    };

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
            "available": docker_available,
            "version": docker_version,
            "error": docker_error,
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
    let mut response = file.data.into_owned().into_response();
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
