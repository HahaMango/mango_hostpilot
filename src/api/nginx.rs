use crate::errors::AppError;
use crate::nginx;
use crate::state::SharedState;
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

const MAX_COMMAND_OUTPUT_BYTES: usize = 4096;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/api/nginx/config", get(get_config).put(update_config))
        .route("/api/nginx/reload", post(reload))
}

#[derive(Debug, Serialize)]
struct NginxConfigResponse {
    path: String,
    content: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateNginxConfigRequest {
    content: String,
}

async fn get_config(
    State(state): State<SharedState>,
) -> Result<Json<NginxConfigResponse>, AppError> {
    let path = state.nginx_config_path.read().await.clone();
    let read_path = path.clone();
    let content = tokio::task::spawn_blocking(move || nginx::read_config(&read_path))
        .await
        .map_err(|_| AppError::internal("读取 Nginx 配置失败"))?
        .map_err(|error| AppError::bad_request("读取 Nginx 配置失败").with_detail(error))?;
    Ok(Json(NginxConfigResponse {
        path: path.to_string_lossy().into_owned(),
        content,
    }))
}

async fn update_config(
    State(state): State<SharedState>,
    Json(body): Json<UpdateNginxConfigRequest>,
) -> Result<StatusCode, AppError> {
    if body.content.len() > nginx::MAX_CONFIG_BYTES {
        return Err(AppError::bad_request("配置内容超过 1 MiB，无法保存"));
    }

    let path = state.nginx_config_path.read().await.clone();
    tokio::task::spawn_blocking(move || nginx::write_config(&path, body.content.as_bytes()))
        .await
        .map_err(|_| AppError::internal("保存 Nginx 配置失败"))?
        .map_err(|error| AppError::bad_request("保存 Nginx 配置失败").with_detail(error))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reload(State(state): State<SharedState>) -> Result<StatusCode, AppError> {
    let path = state.nginx_config_path.read().await.clone();
    run_reload(path).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn run_reload(path: PathBuf) -> Result<(), AppError> {
    let mut child = Command::new("nginx")
        .arg("-s")
        .arg("reload")
        .arg("-c")
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| {
            AppError::bad_gateway("无法执行 Nginx reload").with_detail(error.to_string())
        })?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::internal("无法读取 Nginx 命令输出"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::internal("无法读取 Nginx 命令错误输出"))?;
    let (stdout, stderr) = tokio::join!(
        read_limited(stdout, MAX_COMMAND_OUTPUT_BYTES),
        read_limited(stderr, MAX_COMMAND_OUTPUT_BYTES)
    );
    let output = [stdout?, stderr?].concat();
    let status = child.wait().await.map_err(|error| {
        AppError::bad_gateway("等待 Nginx reload 失败").with_detail(error.to_string())
    })?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&output).trim().to_string();
        let detail = if detail.is_empty() {
            format!("退出状态：{status}")
        } else {
            detail
        };
        return Err(AppError::bad_gateway("Nginx reload 失败").with_detail(detail));
    }
    Ok(())
}

async fn read_limited<R>(mut reader: R, limit: usize) -> Result<Vec<u8>, AppError>
where
    R: AsyncRead + Unpin,
{
    let mut output = Vec::with_capacity(limit);
    let mut buffer = [0u8; 1024];
    loop {
        let count = reader.read(&mut buffer).await.map_err(|error| {
            AppError::bad_gateway("读取 Nginx 命令输出失败").with_detail(error.to_string())
        })?;
        if count == 0 {
            break;
        }
        let remaining = limit.saturating_sub(output.len());
        output.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok(output)
}
