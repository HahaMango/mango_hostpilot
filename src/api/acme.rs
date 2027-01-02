use crate::acme::certs;
use crate::acme::dns::{self, PROVIDERS};
use crate::acme::exec::{self, CancelToken, LineCallback, RunResult, truncate_chars};
use crate::acme::tasks::{CancelOutcome, TaskStatus};
use crate::errors::AppError;
use crate::state::SharedState;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::OwnedMutexGuard;

const MAX_INSTALL_OUTPUT_BYTES: usize = 8192;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/api/acme/certs", get(list_certs))
        .route("/api/acme/certs/{name}", get(get_cert))
        .route("/api/acme/certs/{name}/install", post(install_cert))
        .route("/api/acme/certs/{name}/renew", post(renew_cert))
        .route("/api/acme/dns/providers", get(list_providers))
        .route("/api/acme/dns/providers/{id}", put(update_provider))
        .route("/api/acme/issue", post(issue_cert))
        .route("/api/acme/tasks/active", get(active_task))
        .route("/api/acme/tasks/{id}", get(get_task))
        .route("/api/acme/tasks/{id}/cancel", post(cancel_task))
}

async fn acme_home(state: &SharedState) -> PathBuf {
    state.acme_path.read().await.clone()
}

fn ensure_available(home: &FsPath) -> Result<(), AppError> {
    if crate::acme::is_available(home) {
        Ok(())
    } else {
        Err(AppError::service_unavailable(
            "acme.sh 不可用，请检查 acme.sh 目录配置与 account.conf、dnsapi 目录",
        ))
    }
}

#[derive(Debug, Deserialize)]
struct CertQuery {
    page: Option<usize>,
    page_size: Option<usize>,
    q: Option<String>,
}

async fn list_certs(
    State(state): State<SharedState>,
    Query(query): Query<CertQuery>,
) -> Result<Json<Value>, AppError> {
    let home = acme_home(&state).await;
    let all = tokio::task::spawn_blocking(move || certs::scan_certs(&home))
        .await
        .map_err(|_| AppError::internal("扫描证书失败"))?
        .map_err(|error| AppError::internal("扫描证书失败").with_detail(error))?;

    let keyword = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_lowercase);
    let filtered: Vec<_> = all
        .into_iter()
        .filter(|cert| match &keyword {
            None => true,
            Some(keyword) => {
                cert.name.to_lowercase().contains(keyword)
                    || cert.domain.to_lowercase().contains(keyword)
                    || cert
                        .sans
                        .iter()
                        .any(|san| san.to_lowercase().contains(keyword))
                    || cert
                        .ca
                        .as_deref()
                        .is_some_and(|ca| ca.to_lowercase().contains(keyword))
            }
        })
        .collect();
    let total = filtered.len();
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let page = query.page.unwrap_or(1).max(1);
    let start = (page - 1).saturating_mul(page_size);
    let items: Vec<_> = filtered.into_iter().skip(start).take(page_size).collect();

    Ok(Json(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    })))
}

async fn get_cert(
    State(state): State<SharedState>,
    Path(name): Path<String>,
) -> Result<Json<certs::CertInfo>, AppError> {
    let home = acme_home(&state).await;
    let cert = tokio::task::spawn_blocking(move || certs::find_cert(&home, &name))
        .await
        .map_err(|_| AppError::internal("读取证书失败"))?
        .map_err(|error| AppError::internal("读取证书失败").with_detail(error))?;
    cert.map(Json)
        .ok_or_else(|| AppError::not_found("证书不存在或已损坏"))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstallRequest {
    key_file: String,
    fullchain_file: String,
    #[serde(default)]
    cert_file: String,
    #[serde(default)]
    ca_file: String,
    #[serde(default)]
    reload: bool,
}

async fn validate_install_request(home: &FsPath, request: &InstallRequest) -> Result<(), AppError> {
    let home = home.to_path_buf();
    let request = request.clone();
    tokio::task::spawn_blocking(move || {
        crate::acme::validate_install_path(&home, &request.key_file, "私钥目标路径")?;
        crate::acme::validate_install_path(&home, &request.fullchain_file, "完整证书链目标路径")?;
        for (value, label) in [
            (&request.cert_file, "证书目标路径"),
            (&request.ca_file, "CA 证书目标路径"),
        ] {
            if !value.trim().is_empty() {
                crate::acme::validate_install_path(&home, value, label)?;
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| AppError::internal("校验目标路径失败"))?
    .map_err(AppError::bad_request)
}

async fn ensure_install_dirs(request: &InstallRequest) -> Result<(), AppError> {
    let paths: Vec<String> = [
        &request.key_file,
        &request.fullchain_file,
        &request.cert_file,
        &request.ca_file,
    ]
    .into_iter()
    .map(|value| value.trim().to_string())
    .filter(|value| !value.is_empty())
    .collect();
    tokio::task::spawn_blocking(move || {
        for path in paths {
            let path = FsPath::new(&path);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| format!("无法创建目标目录 {}: {error}", parent.display()))?;
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| AppError::internal("创建目标目录失败"))?
    .map_err(AppError::bad_request)
}

fn build_install_args(domain: &str, is_ecc: bool, request: &InstallRequest) -> Vec<String> {
    let mut args = vec![
        "--install-cert".to_string(),
        "-d".to_string(),
        domain.to_string(),
    ];
    if is_ecc {
        args.push("--ecc".to_string());
    }
    args.push("--key-file".to_string());
    args.push(request.key_file.trim().to_string());
    args.push("--fullchain-file".to_string());
    args.push(request.fullchain_file.trim().to_string());
    for (flag, value) in [
        ("--cert-file", request.cert_file.trim()),
        ("--ca-file", request.ca_file.trim()),
    ] {
        if !value.is_empty() {
            args.push(flag.to_string());
            args.push(value.to_string());
        }
    }
    if request.reload {
        args.push("--reloadcmd".to_string());
        args.push("nginx -s reload".to_string());
    }
    args
}

fn error_detail_from(result: &RunResult) -> String {
    if result.output.is_empty() {
        match result.exit_code {
            Some(code) => format!("退出状态：{code}"),
            None => "acme.sh 被信号终止".to_string(),
        }
    } else {
        truncate_chars(&result.output, 2000)
    }
}

async fn install_cert(
    State(state): State<SharedState>,
    Path(name): Path<String>,
    Json(request): Json<InstallRequest>,
) -> Result<Json<Value>, AppError> {
    let home = acme_home(&state).await;
    ensure_available(&home)?;

    let home_for_scan = home.clone();
    let cert = tokio::task::spawn_blocking(move || certs::find_cert(&home_for_scan, &name))
        .await
        .map_err(|_| AppError::internal("读取证书失败"))?
        .map_err(|error| AppError::internal("读取证书失败").with_detail(error))?
        .ok_or_else(|| AppError::not_found("证书不存在或已损坏"))?;

    validate_install_request(&home, &request).await?;
    ensure_install_dirs(&request).await?;

    let guard = state
        .acme_lock
        .clone()
        .try_lock_owned()
        .map_err(|_| AppError::conflict("已有 ACME 操作正在进行，请稍后再试"))?;

    let base_domain = cert.name.strip_suffix("_ecc").unwrap_or(&cert.name);
    let args = build_install_args(base_domain, cert.is_ecc, &request);
    let script = home.join("acme.sh");
    let result = exec::run(
        &script,
        &home,
        &args,
        Duration::from_secs(crate::acme::SHORT_COMMAND_TIMEOUT_SECS),
        None,
        None,
        Some(MAX_INSTALL_OUTPUT_BYTES),
    )
    .await
    .map_err(|error| AppError::bad_gateway("执行 acme.sh 失败").with_detail(error))?;
    drop(guard);

    if result.timed_out {
        return Err(AppError::bad_gateway("acme.sh install-cert 执行超时"));
    }
    if !result.success {
        return Err(AppError::bad_gateway("acme.sh install-cert 失败")
            .with_detail(error_detail_from(&result)));
    }

    Ok(Json(json!({
        "message": "证书安装成功",
        "output": result.output,
    })))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RenewRequest {
    #[serde(default)]
    force: bool,
}

async fn renew_cert(
    State(state): State<SharedState>,
    Path(name): Path<String>,
    body: Option<Json<RenewRequest>>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let force = body.map(|Json(body)| body.force).unwrap_or(false);
    let home = acme_home(&state).await;
    ensure_available(&home)?;

    let home_for_scan = home.clone();
    let cert = tokio::task::spawn_blocking(move || certs::find_cert(&home_for_scan, &name))
        .await
        .map_err(|_| AppError::internal("读取证书失败"))?
        .map_err(|error| AppError::internal("读取证书失败").with_detail(error))?
        .ok_or_else(|| AppError::not_found("证书不存在或已损坏"))?;
    let base_domain = cert
        .name
        .strip_suffix("_ecc")
        .unwrap_or(&cert.name)
        .to_string();
    crate::acme::validate_domain(&base_domain).map_err(AppError::bad_request)?;

    let guard = state
        .acme_lock
        .clone()
        .try_lock_owned()
        .map_err(|_| AppError::conflict("已有 ACME 操作正在进行，请稍后再试"))?;

    let cancel = Arc::new(CancelToken::new());
    let description = format!(
        "续期证书 {}{}",
        cert.name,
        if force { "（强制重签）" } else { "" }
    );
    let task_id = insert_task(&state, "renew", description, cancel.clone())?;

    let mut args = vec!["--renew".to_string(), "-d".to_string(), base_domain];
    if cert.is_ecc {
        args.push("--ecc".to_string());
    }
    if force {
        args.push("--force".to_string());
    }

    let state_for_task = state.clone();
    let task_id_for_task = task_id.clone();
    tokio::spawn(async move {
        let _guard: OwnedMutexGuard<()> = guard;
        let script = home.join("acme.sh");
        let callback = line_callback(&state_for_task, &task_id_for_task);
        let result = exec::run(
            &script,
            &home,
            &args,
            Duration::from_secs(crate::acme::TASK_TIMEOUT_SECS),
            Some(&cancel),
            Some(callback),
            None,
        )
        .await;
        finalize_run(&state_for_task, &task_id_for_task, result);
    });

    Ok((StatusCode::ACCEPTED, Json(json!({ "task_id": task_id }))))
}

#[derive(Debug, Deserialize)]
struct IssueRequest {
    domains: Vec<String>,
    provider: String,
    key_type: String,
    #[serde(default)]
    staging: bool,
    #[serde(default)]
    install: Option<InstallRequest>,
}

async fn issue_cert(
    State(state): State<SharedState>,
    Json(request): Json<IssueRequest>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let domains = crate::acme::parse_domains(&request.domains).map_err(AppError::bad_request)?;
    crate::acme::validate_key_type(&request.key_type).map_err(AppError::bad_request)?;
    let provider = dns::find_provider(&request.provider)
        .ok_or_else(|| AppError::bad_request("不支持的 DNS provider"))?;

    let home = acme_home(&state).await;
    ensure_available(&home)?;

    if let Some(install) = &request.install {
        validate_install_request(&home, install).await?;
        ensure_install_dirs(install).await?;
    }

    let home_for_read = home.clone();
    let values = tokio::task::spawn_blocking(move || dns::read_account_values(&home_for_read))
        .await
        .map_err(|_| AppError::internal("读取 DNS 凭据失败"))?
        .map_err(|error| AppError::internal("读取 DNS 凭据失败").with_detail(error))?;
    if !dns::provider_configured(provider, &values) {
        return Err(AppError::bad_request(format!(
            "尚未配置 {} 的 DNS 凭据",
            provider.name
        )));
    }

    let email = state.acme_account_email.read().await.clone();

    let guard = state
        .acme_lock
        .clone()
        .try_lock_owned()
        .map_err(|_| AppError::conflict("已有 ACME 操作正在进行，请稍后再试"))?;

    let cancel = Arc::new(CancelToken::new());
    let description = format!(
        "DNS-01 签发 {}（{}，{}）",
        domains[0], provider.name, request.key_type
    );
    let task_id = insert_task(&state, "issue", description, cancel.clone())?;
    if request.staging {
        append_task_line(
            &state,
            &task_id,
            "使用 Let's Encrypt 测试环境（--staging），签发结果不受浏览器信任",
        );
    }

    let mut args = vec![
        "--issue".to_string(),
        "--dns".to_string(),
        format!("dns_{}", provider.id),
    ];
    for domain in &domains {
        args.push("-d".to_string());
        args.push(domain.clone());
    }
    args.push("--keylength".to_string());
    args.push(request.key_type.clone());
    if request.staging {
        args.push("--staging".to_string());
    }
    if !email.trim().is_empty() {
        args.push("--accountemail".to_string());
        args.push(email.trim().to_string());
    }

    let install_args = request.install.as_ref().map(|install| {
        let main = domains[0].strip_prefix("*.").unwrap_or(&domains[0]);
        build_install_args(main, request.key_type.starts_with("ec-"), install)
    });
    let install_requested = request.install.is_some();

    let state_for_task = state.clone();
    let task_id_for_task = task_id.clone();
    tokio::spawn(async move {
        let _guard: OwnedMutexGuard<()> = guard;
        let script = home.join("acme.sh");
        let callback = line_callback(&state_for_task, &task_id_for_task);
        let started = Instant::now();
        let result = exec::run(
            &script,
            &home,
            &args,
            Duration::from_secs(crate::acme::TASK_TIMEOUT_SECS),
            Some(&cancel),
            Some(callback.clone()),
            None,
        )
        .await;
        match result {
            Ok(result) if result.cancelled => {
                finish_task(
                    &state_for_task,
                    &task_id_for_task,
                    TaskStatus::Cancelled,
                    None,
                    None,
                );
            }
            Ok(result) if result.timed_out => {
                finish_task(
                    &state_for_task,
                    &task_id_for_task,
                    TaskStatus::Failed,
                    None,
                    Some("任务超时（超过 15 分钟），已终止 acme.sh".to_string()),
                );
            }
            Ok(result) if result.success => {
                if let Some(install_args) = install_args {
                    if cancel.is_cancelled() {
                        finish_task(
                            &state_for_task,
                            &task_id_for_task,
                            TaskStatus::Cancelled,
                            None,
                            None,
                        );
                        return;
                    }
                    append_task_line(&state_for_task, &task_id_for_task, "签发成功，开始安装证书");
                    let elapsed = started.elapsed();
                    let remaining = Duration::from_secs(crate::acme::TASK_TIMEOUT_SECS)
                        .saturating_sub(elapsed)
                        .max(Duration::from_secs(30));
                    let install_result = exec::run(
                        &script,
                        &home,
                        &install_args,
                        remaining.min(Duration::from_secs(crate::acme::SHORT_COMMAND_TIMEOUT_SECS)),
                        Some(&cancel),
                        Some(callback),
                        None,
                    )
                    .await;
                    match install_result {
                        Ok(result) if result.cancelled => finish_task(
                            &state_for_task,
                            &task_id_for_task,
                            TaskStatus::Cancelled,
                            None,
                            None,
                        ),
                        Ok(result) if result.timed_out => finish_task(
                            &state_for_task,
                            &task_id_for_task,
                            TaskStatus::Failed,
                            None,
                            Some("证书安装超时，已终止 acme.sh".to_string()),
                        ),
                        Ok(result) if result.success => finish_task(
                            &state_for_task,
                            &task_id_for_task,
                            TaskStatus::Succeeded,
                            result.exit_code,
                            None,
                        ),
                        Ok(result) => finish_task(
                            &state_for_task,
                            &task_id_for_task,
                            TaskStatus::Failed,
                            result.exit_code,
                            Some(task_error_summary(
                                &state_for_task,
                                &task_id_for_task,
                                &result,
                            )),
                        ),
                        Err(error) => finish_task(
                            &state_for_task,
                            &task_id_for_task,
                            TaskStatus::Failed,
                            None,
                            Some(error),
                        ),
                    }
                } else if install_requested {
                    finish_task(
                        &state_for_task,
                        &task_id_for_task,
                        TaskStatus::Failed,
                        None,
                        Some("安装参数缺失".to_string()),
                    );
                } else {
                    finish_task(
                        &state_for_task,
                        &task_id_for_task,
                        TaskStatus::Succeeded,
                        result.exit_code,
                        None,
                    );
                }
            }
            Ok(result) => finish_task(
                &state_for_task,
                &task_id_for_task,
                TaskStatus::Failed,
                result.exit_code,
                Some(task_error_summary(
                    &state_for_task,
                    &task_id_for_task,
                    &result,
                )),
            ),
            Err(error) => finish_task(
                &state_for_task,
                &task_id_for_task,
                TaskStatus::Failed,
                None,
                Some(error),
            ),
        }
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "task_id": task_id,
            "status": "running",
            "staging": request.staging,
        })),
    ))
}

fn insert_task(
    state: &SharedState,
    kind: &str,
    description: String,
    cancel: Arc<CancelToken>,
) -> Result<String, AppError> {
    let mut store = state
        .acme_tasks
        .lock()
        .map_err(|_| AppError::internal("任务状态锁定失败"))?;
    store
        .insert(kind, description, cancel)
        .map_err(AppError::internal)
}

fn append_task_line(state: &SharedState, task_id: &str, line: &str) {
    if let Ok(mut store) = state.acme_tasks.lock() {
        store.append_line(task_id, line);
    }
}

fn line_callback(state: &SharedState, task_id: &str) -> LineCallback {
    let state = state.clone();
    let task_id = task_id.to_string();
    Arc::new(move |line: &str| {
        if let Ok(mut store) = state.acme_tasks.lock() {
            store.append_line(&task_id, line);
        }
    })
}

fn finish_task(
    state: &SharedState,
    task_id: &str,
    status: TaskStatus,
    exit_code: Option<i32>,
    error: Option<String>,
) {
    if let Ok(mut store) = state.acme_tasks.lock() {
        store.finish(task_id, status, exit_code, error);
    }
}

fn task_error_summary(state: &SharedState, task_id: &str, result: &RunResult) -> String {
    let tail = state
        .acme_tasks
        .lock()
        .map(|store| store.tail_lines(task_id, 5).join(" | "))
        .unwrap_or_default();
    let tail = truncate_chars(&tail, 600);
    let exit = result
        .exit_code
        .map(|code| code.to_string())
        .unwrap_or_else(|| "未知".to_string());
    if tail.is_empty() {
        format!("acme.sh 退出状态：{exit}")
    } else {
        format!("acme.sh 退出状态：{exit}；{tail}")
    }
}

fn finalize_run(state: &SharedState, task_id: &str, result: Result<RunResult, String>) {
    match result {
        Ok(result) if result.cancelled => {
            finish_task(state, task_id, TaskStatus::Cancelled, None, None);
        }
        Ok(result) if result.timed_out => {
            finish_task(
                state,
                task_id,
                TaskStatus::Failed,
                None,
                Some("任务超时（超过 15 分钟），已终止 acme.sh".to_string()),
            );
        }
        Ok(result) if result.success => {
            finish_task(
                state,
                task_id,
                TaskStatus::Succeeded,
                result.exit_code,
                None,
            );
        }
        Ok(result) => {
            let error = task_error_summary(state, task_id, &result);
            finish_task(
                state,
                task_id,
                TaskStatus::Failed,
                result.exit_code,
                Some(error),
            );
        }
        Err(error) => {
            finish_task(state, task_id, TaskStatus::Failed, None, Some(error));
        }
    }
}

#[derive(Debug, Deserialize)]
struct TaskQuery {
    since: Option<u64>,
}

async fn get_task(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Query(query): Query<TaskQuery>,
) -> Result<Json<Value>, AppError> {
    let view = state
        .acme_tasks
        .lock()
        .map_err(|_| AppError::internal("任务状态锁定失败"))?
        .get_view(&id, query.since.unwrap_or(0))
        .ok_or_else(|| AppError::not_found("任务不存在或已清理"))?;
    Ok(Json(serde_json::to_value(view).unwrap_or(Value::Null)))
}

async fn active_task(State(state): State<SharedState>) -> Json<Value> {
    let view = state
        .acme_tasks
        .lock()
        .ok()
        .and_then(|mut store| store.running_view());
    Json(json!({
        "task": view.and_then(|view| serde_json::to_value(view).ok()),
    }))
}

async fn cancel_task(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let outcome = state
        .acme_tasks
        .lock()
        .map_err(|_| AppError::internal("任务状态锁定失败"))?
        .cancel(&id);
    match outcome {
        CancelOutcome::NotFound => Err(AppError::not_found("任务不存在或已清理")),
        CancelOutcome::NotRunning => Err(AppError::conflict("任务已结束，无法取消")),
        CancelOutcome::Cancelled(view) => {
            Ok(Json(serde_json::to_value(view).unwrap_or(Value::Null)))
        }
    }
}

async fn list_providers(State(state): State<SharedState>) -> Result<Json<Value>, AppError> {
    let home = acme_home(&state).await;
    let values = tokio::task::spawn_blocking(move || dns::read_account_values(&home))
        .await
        .map_err(|_| AppError::internal("读取 DNS 凭据失败"))?
        .map_err(|error| AppError::internal("读取 DNS 凭据失败").with_detail(error))?;
    let items: Vec<Value> = PROVIDERS
        .iter()
        .map(|provider| {
            let fields: Vec<Value> = provider
                .fields
                .iter()
                .map(|field| {
                    let value = values
                        .get(field.env)
                        .map(|value| value.trim())
                        .filter(|value| !value.is_empty());
                    json!({
                        "env": field.env,
                        "label": field.label,
                        "configured": value.is_some(),
                        "masked": value.map(dns::masked_value),
                    })
                })
                .collect();
            json!({
                "id": provider.id,
                "name": provider.name,
                "fields": fields,
                "configured": dns::provider_configured(provider, &values),
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateProviderRequest {
    #[serde(default)]
    values: HashMap<String, String>,
    #[serde(default)]
    clear: bool,
}

async fn update_provider(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(request): Json<UpdateProviderRequest>,
) -> Result<Json<Value>, AppError> {
    let provider =
        dns::find_provider(&id).ok_or_else(|| AppError::not_found("不支持的 DNS provider"))?;
    for key in request.values.keys() {
        if !provider.fields.iter().any(|field| field.env == key) {
            return Err(AppError::bad_request(format!("不支持的凭据字段：{key}")));
        }
    }
    let clearing = request.clear
        || provider.fields.iter().all(|field| {
            request
                .values
                .get(field.env)
                .is_none_or(|value| value.trim().is_empty())
        });
    if !clearing {
        for field in provider.fields {
            let Some(value) = request.values.get(field.env) else {
                return Err(AppError::bad_request(format!(
                    "请填写完整的 {} 凭据，或清空全部字段",
                    provider.name
                )));
            };
            if value.trim().is_empty() {
                return Err(AppError::bad_request(format!(
                    "请填写完整的 {} 凭据，或清空全部字段",
                    provider.name
                )));
            }
            if value.chars().any(char::is_control) {
                return Err(AppError::bad_request("凭据不能包含换行或控制字符"));
            }
        }
    }

    let home = acme_home(&state).await;
    if !home.is_dir() {
        return Err(AppError::bad_request("acme.sh 目录不存在"));
    }
    let home_for_write = home.clone();
    let values = if clearing { None } else { Some(request.values) };
    tokio::task::spawn_blocking(move || {
        dns::save_provider(&home_for_write, provider, values.as_ref())
    })
    .await
    .map_err(|_| AppError::internal("保存 DNS 凭据失败"))?
    .map_err(|error| AppError::internal("保存 DNS 凭据失败").with_detail(error))?;

    Ok(Json(json!({
        "message": if clearing { "DNS 凭据已清空" } else { "DNS 凭据已保存" },
    })))
}
