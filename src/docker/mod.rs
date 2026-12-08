use crate::errors::AppError;
use bollard::Docker;
use bollard::query_parameters::{
    ListContainersOptionsBuilder, ListImagesOptionsBuilder, ListNetworksOptionsBuilder,
    ListVolumesOptionsBuilder, LogsOptions, LogsOptionsBuilder, RemoveContainerOptionsBuilder,
    RemoveImageOptionsBuilder, RemoveVolumeOptionsBuilder, RestartContainerOptionsBuilder,
    StopContainerOptionsBuilder,
};
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};
use std::time::Duration;

pub type DockerClient = Arc<Docker>;

#[derive(Debug, Clone)]
pub struct DockerStatus {
    pub available: bool,
    pub version: String,
    pub error: Option<String>,
}

/// Docker daemon 状态：启动时探测一次，之后按间隔在后台探测并缓存结果。
/// 请求路径只读缓存，daemon 挂掉时立即返回 503，不再等单次请求超时。
pub struct DockerMonitor {
    client: DockerClient,
    status: RwLock<DockerStatus>,
    probe_timeout: Duration,
    probe_interval: Duration,
}

impl DockerMonitor {
    pub fn new(
        socket: &str,
        api_version: &str,
        request_timeout_secs: u64,
        probe_interval_secs: u64,
        probe_timeout_ms: u64,
    ) -> Result<Self, String> {
        let client = connect(socket, api_version, request_timeout_secs)?;
        Ok(Self {
            client,
            status: RwLock::new(DockerStatus {
                available: false,
                version: String::new(),
                error: Some("Docker 状态尚未探测".to_string()),
            }),
            probe_timeout: Duration::from_millis(probe_timeout_ms.max(1)),
            probe_interval: Duration::from_secs(probe_interval_secs.max(1)),
        })
    }

    pub fn client(&self) -> &DockerClient {
        &self.client
    }

    pub fn status(&self) -> DockerStatus {
        self.status
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_status(&self, status: &DockerStatus) {
        *self
            .status
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = status.clone();
    }

    /// 探测一次：`/_ping` 判定可用性，成功后顺带取版本号；任一步超时都视为不可用。
    pub async fn probe(&self) -> DockerStatus {
        let next = match tokio::time::timeout(self.probe_timeout, self.client.ping()).await {
            Err(_) => DockerStatus {
                available: false,
                version: String::new(),
                error: Some("Docker daemon 探测超时".to_string()),
            },
            Ok(Err(err)) => DockerStatus {
                available: false,
                version: String::new(),
                error: Some(format!("Docker daemon 不可用: {err}")),
            },
            Ok(Ok(_)) => {
                let version = tokio::time::timeout(self.probe_timeout, self.client.version())
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .and_then(|info| info.version)
                    .unwrap_or_default();
                DockerStatus {
                    available: true,
                    version,
                    error: None,
                }
            }
        };

        let previous = self.status();
        if previous.available != next.available {
            if next.available {
                tracing::info!("Docker daemon 已恢复（版本 {}）", next.version);
            } else {
                tracing::warn!("{}", next.error.as_deref().unwrap_or("Docker 状态未知"));
            }
        }
        self.set_status(&next);
        next
    }

    pub async fn probe_loop(self: Arc<Self>) {
        let mut ticker = tokio::time::interval(self.probe_interval);
        ticker.tick().await; // 启动时已探测，跳过立即触发的第一次 tick
        loop {
            ticker.tick().await;
            self.probe().await;
        }
    }
}

pub fn connect(
    socket: &str,
    api_version: &str,
    request_timeout_secs: u64,
) -> Result<DockerClient, String> {
    let version = parse_client_version(api_version)?;
    // bollard 的超时覆盖到收到响应头之前，不会截断日志与拉取流
    let docker = Docker::connect_with_unix(socket, request_timeout_secs.max(1), &version)
        .map_err(|e| format!("初始化 Docker 客户端失败: {e}"))?;
    Ok(Arc::new(docker))
}

fn parse_client_version(value: &str) -> Result<bollard::ClientVersion, String> {
    let trimmed = value.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.');
    let major = parts
        .next()
        .and_then(|part| part.parse::<usize>().ok())
        .ok_or_else(|| format!("docker_api_version 非法: {value}"))?;
    let minor = parts
        .next()
        .and_then(|part| part.parse::<usize>().ok())
        .unwrap_or(0);
    Ok(bollard::ClientVersion {
        major_version: major,
        minor_version: minor,
    })
}

fn enum_string<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(text)) => text,
        Ok(other) => other.to_string(),
        Err(_) => String::new(),
    }
}

fn map_error(err: bollard::errors::Error) -> AppError {
    match &err {
        bollard::errors::Error::DockerResponseServerError {
            status_code,
            message,
        } => match *status_code {
            404 => AppError::not_found(message.clone()),
            409 => AppError::conflict(message.clone()),
            403 => AppError::forbidden(message.clone()),
            _ => AppError::bad_gateway(format!("Docker 返回错误（{status_code}）"))
                .with_detail(message.clone()),
        },
        _ => AppError::service_unavailable(format!("Docker daemon 不可用: {err}")),
    }
}

pub async fn containers(
    docker: &Docker,
    all: bool,
    q: Option<&str>,
) -> Result<Vec<Value>, AppError> {
    let options = ListContainersOptionsBuilder::default().all(all).build();
    let list = docker
        .list_containers(Some(options))
        .await
        .map_err(map_error)?;
    let keyword = q.unwrap_or_default().to_lowercase();
    let mut out = Vec::new();
    for item in list {
        let names = item.names.unwrap_or_default();
        if !keyword.is_empty()
            && !names
                .iter()
                .any(|name| name.to_lowercase().contains(&keyword))
            && !item
                .image
                .as_deref()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&keyword)
        {
            continue;
        }
        let ports: Vec<Value> = item
            .ports
            .unwrap_or_default()
            .into_iter()
            .map(|port| {
                json!({
                    "private_port": port.private_port,
                    "public_port": port.public_port,
                    "ip": port.ip,
                    "type": port.typ.as_ref().map(enum_string),
                })
            })
            .collect();
        let state = item.state.as_ref().map(enum_string).unwrap_or_default();
        out.push(json!({
            "id": item.id.unwrap_or_default(),
            "names": names,
            "image": item.image.unwrap_or_default(),
            "state": state,
            "status": item.status.unwrap_or_default(),
            "ports": ports,
            "created": item.created,
        }));
    }
    Ok(out)
}

pub async fn inspect_container(docker: &Docker, id: &str) -> Result<Value, AppError> {
    let info = docker
        .inspect_container(id, None)
        .await
        .map_err(map_error)?;
    let config = info.config.unwrap_or_default();
    let state = info.state.unwrap_or_default();
    let mounts = info
        .mounts
        .unwrap_or_default()
        .into_iter()
        .map(|mount| {
            json!({
                "source": mount.source,
                "destination": mount.destination,
                "type": mount.typ.map(|t| format!("{t:?}")),
                "mode": mount.mode,
                "rw": mount.rw,
            })
        })
        .collect::<Vec<_>>();
    let ports = info
        .network_settings
        .and_then(|settings| settings.ports)
        .map(|ports| serde_json::to_value(ports).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    Ok(json!({
        "id": info.id.unwrap_or_default(),
        "name": info.name.unwrap_or_default(),
        "image": config.image.unwrap_or_default(),
        "command": config.cmd.unwrap_or_default(),
        "env": config.env.unwrap_or_default(),
        "status": state.status.as_ref().map(enum_string),
        "running": state.running,
        "started_at": state.started_at,
        "restart_count": info.restart_count,
        "ports": ports,
        "mounts": mounts,
    }))
}

pub async fn container_action(docker: &Docker, id: &str, action: &str) -> Result<(), AppError> {
    match action {
        "start" => docker.start_container(id, None).await.map(|_| ()),
        "pause" => docker.pause_container(id).await,
        "unpause" => docker.unpause_container(id).await,
        "stop" => {
            let options = StopContainerOptionsBuilder::default().t(10).build();
            docker.stop_container(id, Some(options)).await.map(|_| ())
        }
        "restart" => {
            let options = RestartContainerOptionsBuilder::default().t(10).build();
            docker.restart_container(id, Some(options)).await
        }
        other => {
            return Err(AppError::bad_request(format!("不支持的操作 {other}")));
        }
    }
    .map_err(map_error)
}

pub async fn remove_container(
    docker: &Docker,
    id: &str,
    force: bool,
    volumes: bool,
) -> Result<(), AppError> {
    let options = RemoveContainerOptionsBuilder::default()
        .force(force)
        .v(volumes)
        .build();
    docker
        .remove_container(id, Some(options))
        .await
        .map_err(map_error)
}

pub async fn images(docker: &Docker) -> Result<Vec<Value>, AppError> {
    let options = ListImagesOptionsBuilder::default().all(false).build();
    let list = docker.list_images(Some(options)).await.map_err(map_error)?;
    Ok(list
        .into_iter()
        .map(|item| {
            json!({
                "id": item.id,
                "tags": item.repo_tags,
                "size": item.size,
                "created": item.created,
            })
        })
        .collect())
}

pub async fn remove_image(docker: &Docker, id: &str, force: bool) -> Result<Vec<Value>, AppError> {
    let options = RemoveImageOptionsBuilder::default().force(force).build();
    let result = docker
        .remove_image(id, Some(options), None)
        .await
        .map_err(map_error)?;
    Ok(result
        .into_iter()
        .map(|item| json!({ "untagged": item.untagged, "deleted": item.deleted }))
        .collect())
}

pub async fn networks(docker: &Docker) -> Result<Vec<Value>, AppError> {
    let options = ListNetworksOptionsBuilder::default().build();
    let list = docker
        .list_networks(Some(options))
        .await
        .map_err(map_error)?;
    let mut out = Vec::new();
    for item in list {
        let id = item.id.unwrap_or_default();
        let container_count = match docker.inspect_network(&id, None).await {
            Ok(inspect) => inspect.containers.map(|map| map.len()).unwrap_or(0),
            Err(_) => 0,
        };
        out.push(json!({
            "id": id,
            "name": item.name.unwrap_or_default(),
            "driver": item.driver.unwrap_or_default(),
            "scope": item.scope.unwrap_or_default(),
            "container_count": container_count,
        }));
    }
    Ok(out)
}

pub async fn remove_network(docker: &Docker, id: &str) -> Result<(), AppError> {
    docker.remove_network(id).await.map_err(map_error)
}

pub async fn volumes(docker: &Docker) -> Result<Vec<Value>, AppError> {
    let options = ListVolumesOptionsBuilder::default().build();
    let response = docker
        .list_volumes(Some(options))
        .await
        .map_err(map_error)?;
    Ok(response
        .volumes
        .unwrap_or_default()
        .into_iter()
        .map(|volume| {
            json!({
                "name": volume.name,
                "driver": volume.driver,
                "mountpoint": volume.mountpoint,
                "created_at": volume.created_at.map(|t| t.to_string()),
            })
        })
        .collect())
}

pub async fn remove_volume(docker: &Docker, name: &str) -> Result<(), AppError> {
    let options = RemoveVolumeOptionsBuilder::default().build();
    docker
        .remove_volume(name, Some(options))
        .await
        .map_err(map_error)
}

pub async fn summary(docker: &Docker) -> Result<Value, AppError> {
    let options = ListContainersOptionsBuilder::default().all(true).build();
    let list = docker
        .list_containers(Some(options))
        .await
        .map_err(map_error)?;
    let mut running = 0;
    let mut exited = 0;
    let mut paused = 0;
    let mut created = 0;
    for item in &list {
        let state = item.state.as_ref().map(enum_string).unwrap_or_default();
        match state.as_str() {
            "running" => running += 1,
            "exited" => exited += 1,
            "paused" => paused += 1,
            "created" => created += 1,
            _ => {}
        }
    }
    Ok(json!({
        "running": running,
        "exited": exited,
        "paused": paused,
        "created": created,
        "total": list.len(),
    }))
}

pub fn log_stream_options(follow: bool, tail: u32) -> LogsOptions {
    let tail = if follow {
        "100".to_string()
    } else {
        tail.to_string()
    };
    LogsOptionsBuilder::default()
        .follow(follow)
        .stdout(true)
        .stderr(true)
        .timestamps(true)
        .tail(&tail)
        .build()
}
