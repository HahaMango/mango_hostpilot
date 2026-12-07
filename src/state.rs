use crate::auth::{LoginLimiter, SessionStore};
use crate::config::Config;
use crate::docker::DockerClient;
use crate::errors::AppError;
use crate::systemd::Systemd;
use std::sync::Arc;

pub struct AppState {
    pub config: Config,
    pub sessions: SessionStore,
    pub limiter: LoginLimiter,
    pub systemd: Systemd,
    pub docker: Option<DockerClient>,
    pub docker_error: Option<String>,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub async fn new(config: Config) -> Result<Self, String> {
        let ttl = std::time::Duration::from_secs(config.session_ttl_hours.max(1) * 3600);
        let (docker, docker_error) =
            match crate::docker::connect(&config.docker_socket, &config.docker_api_version) {
                Ok(client) => (Some(client), None),
                Err(err) => {
                    tracing::warn!("Docker 不可用: {err}");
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

    pub fn docker(&self) -> Result<&DockerClient, AppError> {
        self.docker.as_ref().ok_or_else(|| {
            AppError::service_unavailable(
                self.docker_error
                    .clone()
                    .unwrap_or_else(|| "Docker daemon 不可用".to_string()),
            )
        })
    }
}
