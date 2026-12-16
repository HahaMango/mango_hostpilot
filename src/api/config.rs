use crate::config::{self, MAX_SESSION_TTL_HOURS};
use crate::errors::AppError;
use crate::state::SharedState;
use axum::{Json, Router, extract::State, routing::get};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub fn routes() -> Router<SharedState> {
    Router::new().route("/api/config", get(get_config).patch(update_config))
}

#[derive(Debug, Serialize)]
struct ConfigResponse {
    cookie_secure: bool,
    session_ttl_hours: u64,
    nginx_config_path: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateConfigRequest {
    cookie_secure: Option<bool>,
    session_ttl_hours: Option<u64>,
    nginx_config_path: Option<String>,
}

async fn get_config(State(state): State<SharedState>) -> Json<ConfigResponse> {
    let cookie_secure = *state.cookie_secure.read().await;
    let session_ttl_hours = state.sessions.ttl().as_secs() / 3600;
    let nginx_config_path = state
        .nginx_config_path
        .read()
        .await
        .to_string_lossy()
        .into_owned();
    Json(ConfigResponse {
        cookie_secure,
        session_ttl_hours,
        nginx_config_path,
    })
}

async fn update_config(
    State(state): State<SharedState>,
    Json(body): Json<UpdateConfigRequest>,
) -> Result<Json<ConfigResponse>, AppError> {
    if body.cookie_secure.is_none()
        && body.session_ttl_hours.is_none()
        && body.nginx_config_path.is_none()
    {
        return Err(AppError::bad_request("至少需要提供一个可修改的配置项"));
    }
    if body
        .session_ttl_hours
        .is_some_and(|hours| !(1..=MAX_SESSION_TTL_HOURS).contains(&hours))
    {
        return Err(AppError::bad_request(format!(
            "会话时长必须在 1 到 {MAX_SESSION_TTL_HOURS} 小时之间"
        )));
    }
    if body
        .nginx_config_path
        .as_deref()
        .is_some_and(|path| path.trim().is_empty() || !std::path::Path::new(path).is_absolute())
    {
        return Err(AppError::bad_request(
            "Nginx 配置文件路径必须是非空绝对路径",
        ));
    }

    let _write_guard = state.config_write_lock.lock().await;
    let path = state.config_path.clone();
    let cookie_secure = body.cookie_secure;
    let session_ttl_hours = body.session_ttl_hours;
    let nginx_config_path = body.nginx_config_path;
    let nginx_path_for_write = nginx_config_path.clone();
    tokio::task::spawn_blocking(move || {
        config::write_runtime_settings(
            &path,
            cookie_secure,
            session_ttl_hours,
            nginx_path_for_write,
        )
    })
    .await
    .map_err(|_| AppError::internal("配置文件写入失败"))?
    .map_err(|error| AppError::internal("配置文件写入失败").with_detail(error))?;

    if let Some(hours) = session_ttl_hours {
        state.sessions.set_ttl(Duration::from_secs(hours * 3600));
    }
    if let Some(enabled) = cookie_secure {
        *state.cookie_secure.write().await = enabled;
    }
    if let Some(path) = nginx_config_path {
        *state.nginx_config_path.write().await = path.into();
    }

    let cookie_secure = *state.cookie_secure.read().await;
    let session_ttl_hours = state.sessions.ttl().as_secs() / 3600;
    let nginx_config_path = state
        .nginx_config_path
        .read()
        .await
        .to_string_lossy()
        .into_owned();
    Ok(Json(ConfigResponse {
        cookie_secure,
        session_ttl_hours,
        nginx_config_path,
    }))
}
