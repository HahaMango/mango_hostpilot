use crate::auth::{LoginLimiter, SessionStore};
use crate::config::Config;
use crate::docker::{DockerClient, DockerMonitor, DockerStatus};
use crate::errors::AppError;
use crate::systemd::Systemd;
use std::sync::Arc;

pub struct AppState {
    pub config: Config,
    pub sessions: SessionStore,
    pub limiter: LoginLimiter,
    pub systemd: Systemd,
    pub docker: Option<Arc<DockerMonitor>>,
    pub docker_error: Option<String>,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub async fn new(config: Config) -> Result<Self, String> {
        let ttl = std::time::Duration::from_secs(config.session_ttl_hours.max(1) * 3600);
        let (docker, docker_error) = match DockerMonitor::new(
            &config.docker_socket,
            &config.docker_api_version,
            config.docker_request_timeout_secs,
            config.docker_probe_interval_secs,
            config.docker_probe_timeout_ms,
        ) {
            Ok(monitor) => {
                let monitor = Arc::new(monitor);
                let status = monitor.probe().await;
                if status.available {
                    tracing::info!("Docker 已连接（版本 {}）", status.version);
                } else {
                    tracing::warn!("{}", status.error.as_deref().unwrap_or("Docker 状态未知"));
                }
                (Some(monitor), None)
            }
            Err(err) => {
                tracing::warn!("Docker 客户端初始化失败: {err}");
                (None, Some(err))
            }
        };
        Ok(Self {
            config,
            sessions: SessionStore::new(ttl),
            limiter: LoginLimiter::new(),
            systemd: Systemd::detect().await,
            docker,
            docker_error,
        })
    }

    /// 起后台探测任务；daemon 恢复后无需重启进程即可重新可用。
    pub fn start_docker_probe(&self) {
        if let Some(monitor) = &self.docker {
            let monitor = monitor.clone();
            tokio::spawn(async move { monitor.probe_loop().await });
        }
    }

    pub fn docker(&self) -> Result<&DockerClient, AppError> {
        let monitor = self.docker.as_ref().ok_or_else(|| {
            AppError::service_unavailable(
                self.docker_error
                    .clone()
                    .unwrap_or_else(|| "Docker daemon 不可用".to_string()),
            )
        })?;
        let status = monitor.status();
        if !status.available {
            return Err(AppError::service_unavailable(
                status
                    .error
                    .unwrap_or_else(|| "Docker daemon 不可用".to_string()),
            ));
        }
        Ok(monitor.client())
    }

    /// 缓存的 Docker 状态，供 `/api/system/info` 直接返回，不触发网络请求。
    pub fn docker_status(&self) -> DockerStatus {
        match &self.docker {
            Some(monitor) => monitor.status(),
            None => DockerStatus {
                available: false,
                version: String::new(),
                error: self
                    .docker_error
                    .clone()
                    .or_else(|| Some("Docker daemon 不可用".to_string())),
            },
        }
    }
}
