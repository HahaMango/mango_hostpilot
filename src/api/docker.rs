use super::stream;
use crate::errors::AppError;
use crate::state::SharedState;
use axum::response::sse::{Event, Sse};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post},
};
use futures::{Stream, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/api/docker/containers", get(list_containers))
        .route("/api/docker/containers/{id}", get(inspect_container))
        .route("/api/docker/containers/{id}", delete(remove_container))
        .route("/api/docker/containers/{id}/start", post(start))
        .route("/api/docker/containers/{id}/stop", post(stop))
        .route("/api/docker/containers/{id}/restart", post(restart))
        .route("/api/docker/containers/{id}/pause", post(pause))
        .route("/api/docker/containers/{id}/unpause", post(unpause))
        .route("/api/docker/containers/{id}/logs", get(container_logs))
        .route(
            "/api/docker/containers/{id}/logs/stream",
            get(container_logs_stream),
        )
        .route("/api/docker/images", get(list_images))
        .route("/api/docker/images/{id}", delete(remove_image))
        .route("/api/docker/images/pull/stream", get(pull_image))
        .route("/api/docker/networks", get(list_networks))
        .route("/api/docker/networks/{id}", delete(remove_network))
        .route("/api/docker/volumes", get(list_volumes))
        .route("/api/docker/volumes/{name}", delete(remove_volume))
        .route("/api/docker/summary", get(summary))
}

#[derive(Debug, Deserialize)]
struct ContainersQuery {
    all: Option<bool>,
    q: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LogsQuery {
    lines: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct RemoveContainerQuery {
    force: Option<bool>,
    volumes: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct RemoveImageQuery {
    force: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct PullQuery {
    image: String,
}

async fn list_containers(
    State(state): State<SharedState>,
    Query(query): Query<ContainersQuery>,
) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    let containers =
        crate::docker::containers(docker, query.all.unwrap_or(false), query.q.as_deref()).await?;
    Ok(Json(json!({ "containers": containers })))
}

async fn inspect_container(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    Ok(Json(crate::docker::inspect_container(docker, &id).await?))
}

async fn run_action(state: &SharedState, id: &str, action: &str) -> Result<StatusCode, AppError> {
    let docker = state.docker().await?;
    crate::docker::container_action(docker, id, action).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn start(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    run_action(&state, &id, "start").await
}

async fn stop(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    run_action(&state, &id, "stop").await
}

async fn restart(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    run_action(&state, &id, "restart").await
}

async fn pause(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    run_action(&state, &id, "pause").await
}

async fn unpause(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    run_action(&state, &id, "unpause").await
}

async fn remove_container(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Query(query): Query<RemoveContainerQuery>,
) -> Result<StatusCode, AppError> {
    let docker = state.docker().await?;
    crate::docker::remove_container(
        docker,
        &id,
        query.force.unwrap_or(false),
        query.volumes.unwrap_or(false),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn container_logs(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    let requested = query.lines.unwrap_or(200).max(1);
    let truncated = requested > 2000;
    let lines = requested.min(2000);
    let options = crate::docker::log_stream_options(false, lines);
    let stream = docker.logs(&id, Some(options));
    futures::pin_mut!(stream);
    let mut entries = Vec::new();
    while let Some(item) = stream.next().await {
        let output =
            item.map_err(|e| AppError::service_unavailable(format!("Docker daemon 不可用: {e}")))?;
        if let Some((source, message)) = stream::log_output_parts(output) {
            let (time, message) = stream::split_timestamp(&message);
            entries.push(json!({
                "time": time,
                "source": source,
                "message": message,
            }));
        }
    }
    Ok(Json(json!({
        "lines": entries,
        "truncated": truncated,
        "count": entries.len(),
    })))
}

async fn container_logs_stream(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, AppError> {
    let docker = state.docker().await?.clone();
    Ok(stream::sse(stream::docker_log_stream(
        docker, id, true, 100,
    )))
}

async fn list_images(State(state): State<SharedState>) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    Ok(Json(json!({
        "images": crate::docker::images(docker).await?,
    })))
}

async fn remove_image(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Query(query): Query<RemoveImageQuery>,
) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    let result = crate::docker::remove_image(docker, &id, query.force.unwrap_or(false)).await?;
    Ok(Json(json!({ "deleted": result })))
}

async fn pull_image(
    State(state): State<SharedState>,
    Query(query): Query<PullQuery>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, AppError> {
    let image = query.image.trim().to_string();
    if image.is_empty() {
        return Err(AppError::bad_request("缺少 image 参数"));
    }
    let docker = state.docker().await?.clone();
    Ok(stream::sse(stream::image_pull_stream(docker, image)))
}

async fn list_networks(State(state): State<SharedState>) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    Ok(Json(json!({
        "networks": crate::docker::networks(docker).await?,
    })))
}

async fn remove_network(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    let docker = state.docker().await?;
    crate::docker::remove_network(docker, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_volumes(State(state): State<SharedState>) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    Ok(Json(json!({
        "volumes": crate::docker::volumes(docker).await?,
    })))
}

async fn remove_volume(
    State(state): State<SharedState>,
    Path(name): Path<String>,
) -> Result<StatusCode, AppError> {
    let docker = state.docker().await?;
    crate::docker::remove_volume(docker, &name).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn summary(State(state): State<SharedState>) -> Result<Json<Value>, AppError> {
    let docker = state.docker().await?;
    Ok(Json(crate::docker::summary(docker).await?))
}
