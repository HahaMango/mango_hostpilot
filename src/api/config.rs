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
    acme_path: String,
    acme_account_email: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateConfigRequest {
    cookie_secure: Option<bool>,
    session_ttl_hours: Option<u64>,
    nginx_config_path: Option<String>,
    acme_path: Option<String>,
    acme_account_email: Option<String>,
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
    let acme_path = state.acme_path.read().await.to_string_lossy().into_owned();
    let acme_account_email = state.acme_account_email.read().await.clone();
    Json(ConfigResponse {
        cookie_secure,
        session_ttl_hours,
        nginx_config_path,
        acme_path,
        acme_account_email,
    })
}

async fn update_config(
    State(state): State<SharedState>,
    Json(body): Json<UpdateConfigRequest>,
) -> Result<Json<ConfigResponse>, AppError> {
    if body.cookie_secure.is_none()
        && body.session_ttl_hours.is_none()
        && body.nginx_config_path.is_none()
        && body.acme_path.is_none()
        && body.acme_account_email.is_none()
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
    if let Some(acme_path) = body.acme_path.as_deref() {
        config::validate_acme_path(acme_path).map_err(AppError::bad_request)?;
        let meta = tokio::fs::metadata(acme_path)
            .await
            .map_err(|_| AppError::bad_request("acme.sh 目录不存在或无法访问"))?;
        if !meta.is_dir() {
            return Err(AppError::bad_request("acme.sh 路径不是目录"));
        }
    }
    if let Some(email) = body.acme_account_email.as_deref() {
        config::validate_account_email(email).map_err(AppError::bad_request)?;
    }

    let _write_guard = state.config_write_lock.lock().await;
    let path = state.config_path.clone();
    let cookie_secure = body.cookie_secure;
    let session_ttl_hours = body.session_ttl_hours;
    let nginx_config_path = body.nginx_config_path;
    let nginx_path_for_write = nginx_config_path.clone();
    let acme_path = body.acme_path;
    let acme_path_for_write = acme_path.clone();
    let acme_account_email = body.acme_account_email;
    let email_for_write = acme_account_email.clone();
    tokio::task::spawn_blocking(move || {
        config::write_runtime_settings(
            &path,
            cookie_secure,
            session_ttl_hours,
            nginx_path_for_write,
            acme_path_for_write,
            email_for_write,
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
    if let Some(path) = acme_path {
        *state.acme_path.write().await = path.into();
    }
    if let Some(email) = acme_account_email {
        *state.acme_account_email.write().await = email.trim().to_string();
    }

    let cookie_secure = *state.cookie_secure.read().await;
    let session_ttl_hours = state.sessions.ttl().as_secs() / 3600;
    let nginx_config_path = state
        .nginx_config_path
        .read()
        .await
        .to_string_lossy()
        .into_owned();
    let acme_path = state.acme_path.read().await.to_string_lossy().into_owned();
    let acme_account_email = state.acme_account_email.read().await.clone();
    Ok(Json(ConfigResponse {
        cookie_secure,
        session_ttl_hours,
        nginx_config_path,
        acme_path,
        acme_account_email,
    }))
}
