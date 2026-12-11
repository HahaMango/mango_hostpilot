use crate::errors::AppError;
use crate::state::SharedState;
use crate::systemd::Systemd;
use crate::watchlist::{self, WatchItem, WatchKind};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/api/watch", get(list))
        .route("/api/watch/{kind}/{key}", put(add).delete(remove))
}

#[derive(Debug, Deserialize)]
struct AddRequest {
    description: Option<String>,
}

async fn list(State(state): State<SharedState>) -> Json<Value> {
    let items = state.watchlist.lock().await.clone();
    let docker = state.docker().await;
    let mut rows = Vec::with_capacity(items.len());
    for item in &items {
        let probe = match item.kind {
            WatchKind::Systemd => state.systemd.show(&item.key).await.map(
                |detail| json!({ "active": detail["active_state"], "sub": detail["sub_state"] }),
            ),
            WatchKind::Docker => match &docker {
                Ok(client) => crate::docker::inspect_container(client, &item.key)
                    .await
                    .map(|info| json!({ "id": info["id"], "state": info["status"] })),
                Err(err) => Err(AppError::service_unavailable(err.message.clone())),
            },
        };
        rows.push(row(item, probe));
    }
    Json(json!({ "items": rows }))
}

fn row(item: &WatchItem, probe: Result<Value, AppError>) -> Value {
    let mut row = json!({
        "kind": item.kind.as_str(),
        "key": item.key,
        "name": item.name,
        "description": item.description,
        "added_at": item.added_at,
        "missing": false,
        "error": null,
    });
    match probe {
        Ok(Value::Object(extra)) => {
            if let Some(obj) = row.as_object_mut() {
                obj.extend(extra);
            }
        }
        Ok(_) => {}
        Err(err) if err.status == StatusCode::NOT_FOUND => row["missing"] = json!(true),
        Err(err) => row["error"] = json!(err.message),
    }
    row
}

async fn add(
    State(state): State<SharedState>,
    Path((kind, key)): Path<(String, String)>,
    body: Option<Json<AddRequest>>,
) -> Result<Json<WatchItem>, AppError> {
    let kind = WatchKind::parse(&kind)?;
    validate_key(kind, &key)?;
    let mut guard = state.watchlist.lock().await;
    if let Some(existing) = guard
        .iter()
        .find(|item| item.kind == kind && item.key == key)
    {
        return Ok(Json(existing.clone()));
    }
    let (name, description) = match kind {
        WatchKind::Systemd => {
            let detail = state.systemd.show(&key).await?;
            (
                key.strip_suffix(".service").unwrap_or(&key).to_string(),
                text(&detail, "description"),
            )
        }
        WatchKind::Docker => {
            let docker = state.docker().await?;
            let info = crate::docker::inspect_container(docker, &key).await?;
            (key.clone(), text(&info, "image"))
        }
    };
    let description = body
        .and_then(|Json(request)| request.description)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or(description);
    let item = WatchItem {
        kind,
        key,
        name,
        description,
        added_at: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
    };
    let mut next = guard.clone();
    next.push(item.clone());
    watchlist::save(&state.watchlist_path, &next).await?;
    *guard = next;
    Ok(Json(item))
}

async fn remove(
    State(state): State<SharedState>,
    Path((kind, key)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    let kind = WatchKind::parse(&kind)?;
    let mut guard = state.watchlist.lock().await;
    let next: Vec<WatchItem> = guard
        .iter()
        .filter(|item| !(item.kind == kind && item.key == key))
        .cloned()
        .collect();
    if next.len() != guard.len() {
        watchlist::save(&state.watchlist_path, &next).await?;
        *guard = next;
    }
    Ok(StatusCode::NO_CONTENT)
}

fn validate_key(kind: WatchKind, key: &str) -> Result<(), AppError> {
    match kind {
        WatchKind::Systemd => Systemd::validate_unit(key),
        WatchKind::Docker => {
            let mut bytes = key.bytes();
            let valid = matches!(bytes.next(), Some(b) if b.is_ascii_alphanumeric())
                && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
            if valid {
                Ok(())
            } else {
                Err(AppError::bad_request("容器名非法"))
            }
        }
    }
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_string()
}
