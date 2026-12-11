use super::stream;
use crate::errors::AppError;
use crate::state::SharedState;
use crate::systemd::Systemd;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/api/systemd/units", get(list_units))
        .route("/api/systemd/summary", get(summary))
        .route("/api/systemd/units/{name}", get(unit_detail))
        .route("/api/systemd/units/{name}/start", post(start))
        .route("/api/systemd/units/{name}/stop", post(stop))
        .route("/api/systemd/units/{name}/restart", post(restart))
        .route("/api/systemd/units/{name}/reload", post(reload))
        .route("/api/systemd/units/{name}/enable", post(enable))
        .route("/api/systemd/units/{name}/disable", post(disable))
        .route("/api/systemd/units/{name}/logs", get(logs))
}

#[derive(Debug, Deserialize)]
struct UnitsQuery {
    #[serde(rename = "type")]
    unit_type: Option<String>,
    state: Option<String>,
    q: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LogsQuery {
    date: Option<String>,
    before: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct EnableQuery {
    now: Option<bool>,
}

async fn list_units(
    State(state): State<SharedState>,
    Query(query): Query<UnitsQuery>,
) -> Result<Json<Value>, AppError> {
    let unit_type = Systemd::validate_unit_type(query.unit_type.as_deref())?;
    let unit_state = Systemd::validate_unit_state(query.state.as_deref())?;
    let units = state
        .systemd
        .units(unit_type, unit_state, query.q.as_deref())
        .await?;
    Ok(Json(json!({ "units": units })))
}

async fn summary(State(state): State<SharedState>) -> Result<Json<Value>, AppError> {
    Ok(Json(state.systemd.summary().await?))
}

async fn unit_detail(
    State(state): State<SharedState>,
    Path(name): Path<String>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(state.systemd.show(&name).await?))
}

async fn run_action(state: &SharedState, name: &str, verb: &str) -> Result<Json<Value>, AppError> {
    Ok(Json(state.systemd.action(name, verb).await?))
}

async fn start(
    State(state): State<SharedState>,
    Path(name): Path<String>,
) -> Result<Json<Value>, AppError> {
    run_action(&state, &name, "start").await
}

async fn stop(
    State(state): State<SharedState>,
    Path(name): Path<String>,
) -> Result<Json<Value>, AppError> {
    run_action(&state, &name, "stop").await
}

async fn restart(
    State(state): State<SharedState>,
    Path(name): Path<String>,
) -> Result<Json<Value>, AppError> {
    run_action(&state, &name, "restart").await
}

async fn reload(
    State(state): State<SharedState>,
    Path(name): Path<String>,
) -> Result<Json<Value>, AppError> {
    run_action(&state, &name, "reload").await
}

async fn enable(
    State(state): State<SharedState>,
    Path(name): Path<String>,
    Query(query): Query<EnableQuery>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(
        state
            .systemd
            .set_enabled(&name, true, query.now.unwrap_or(false))
            .await?,
    ))
}

async fn disable(
    State(state): State<SharedState>,
    Path(name): Path<String>,
    Query(query): Query<EnableQuery>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(
        state
            .systemd
            .set_enabled(&name, false, query.now.unwrap_or(false))
            .await?,
    ))
}

async fn logs(
    State(state): State<SharedState>,
    Path(name): Path<String>,
    Query(query): Query<LogsQuery>,
) -> Result<Json<Value>, AppError> {
    let (since, until) = stream::day_range(query.date.as_deref())?;
    let limit = stream::log_limit(query.limit)?;
    let before = stream::log_before(query.before)?;
    let page = state
        .systemd
        .history(&name, since, until, before.as_deref(), limit)
        .await?;
    Ok(Json(json!({
        "lines": page.lines,
        "has_more": page.has_more,
        "next_before": page.next_before,
        "count": page.lines.len(),
    })))
}
