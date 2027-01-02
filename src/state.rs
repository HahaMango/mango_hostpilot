use crate::acme::tasks::AcmeTaskStore;
use crate::auth::{LoginLimiter, SessionStore};
use crate::config::Config;
use crate::docker::{self, DockerClient, DockerStatus};
use crate::errors::AppError;
use crate::sampler::Sampler;
use crate::systemd::Systemd;
use crate::watchlist::{self, WatchItem};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const DOCKER_OK_TTL: Duration = Duration::from_secs(15 * 60);
const DOCKER_FAIL_TTL: Duration = Duration::from_secs(3);

pub struct AppState {
    pub config: Config,
    pub config_path: PathBuf,
    pub nginx_config_path: tokio::sync::RwLock<PathBuf>,
    pub acme_path: tokio::sync::RwLock<PathBuf>,
    pub acme_account_email: tokio::sync::RwLock<String>,
    pub acme_lock: Arc<Mutex<()>>,
    pub acme_tasks: Arc<std::sync::Mutex<AcmeTaskStore>>,
    pub cookie_secure: tokio::sync::RwLock<bool>,
    pub config_write_lock: Mutex<()>,
    pub password_hash: tokio::sync::RwLock<String>,
    pub password_operations: tokio::sync::RwLock<()>,
    pub sessions: SessionStore,
    pub limiter: LoginLimiter,
    pub systemd: Systemd,
    pub docker: Option<DockerClient>,
    pub docker_error: Option<String>,
    pub docker_probe: Mutex<Option<(Instant, DockerStatus)>>,
    pub watchlist: Mutex<Vec<WatchItem>>,
    pub watchlist_path: PathBuf,
    pub sampler: Arc<Sampler>,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub async fn new(config: Config, config_path: &Path) -> Result<Self, String> {
        let ttl = std::time::Duration::from_secs(config.session_ttl_hours.max(1) * 3600);
        let watchlist_path = watchlist::path_for(config_path);
        watchlist::check_writable(&watchlist_path)?;
        let watch_items = watchlist::load(&watchlist_path);
        let (docker, docker_error) = match docker::connect(
            &config.docker_socket,
            &config.docker_api_version,
            config.docker_request_timeout_secs,
        ) {
            Ok(client) => {
                let status = docker::probe(&client).await;
                if status.available {
                    tracing::info!("Docker 已连接（版本 {}）", status.version);
                } else {
                    tracing::warn!("{}", status.error.as_deref().unwrap_or("Docker 状态未知"));
                }
                (Some(client), None)
            }
            Err(err) => {
                tracing::warn!("Docker 客户端初始化失败: {err}");
                (None, Some(err))
            }
        };
        let cookie_secure = config.cookie_secure;
        let nginx_config_path = PathBuf::from(&config.nginx_config_path);
        let acme_path = PathBuf::from(&config.acme_path);
        let acme_account_email = config.acme_account_email.trim().to_string();
        Ok(Self {
            nginx_config_path: tokio::sync::RwLock::new(nginx_config_path),
            acme_path: tokio::sync::RwLock::new(acme_path),
            acme_account_email: tokio::sync::RwLock::new(acme_account_email),
            acme_lock: Arc::new(Mutex::new(())),
            acme_tasks: Arc::new(std::sync::Mutex::new(AcmeTaskStore::new())),
            cookie_secure: tokio::sync::RwLock::new(cookie_secure),
            config_write_lock: Mutex::new(()),
            password_hash: tokio::sync::RwLock::new(config.password_hash.clone()),
            config,
            config_path: config_path.to_path_buf(),
            password_operations: tokio::sync::RwLock::new(()),
            sessions: SessionStore::new(ttl),
            limiter: LoginLimiter::new(),
            systemd: Systemd::detect().await,
            docker,
            docker_error,
            docker_probe: Mutex::new(None),
            watchlist: Mutex::new(watch_items),
            watchlist_path,
            sampler: Sampler::start(),
        })
    }

    /// 探测 Docker daemon（带缓存），不可用时返回 503。
    pub async fn docker(&self) -> Result<&DockerClient, AppError> {
        let client = self.docker.as_ref().ok_or_else(|| {
            AppError::service_unavailable(
                self.docker_error
                    .clone()
                    .unwrap_or_else(|| "Docker daemon 不可用".to_string()),
            )
        })?;
        let status = self.probe_cached(client).await;
        if !status.available {
            return Err(AppError::service_unavailable(
                status
                    .error
                    .unwrap_or_else(|| "Docker daemon 不可用".to_string()),
            ));
        }
        Ok(client)
    }

    /// 探测 Docker 状态（带缓存），供 `/api/system/info` 使用。
    pub async fn docker_status(&self) -> DockerStatus {
        match &self.docker {
            Some(client) => self.probe_cached(client).await,
            None => DockerStatus {
                available: false,
                version: String::new(),
                error: Some(
                    self.docker_error
                        .clone()
                        .unwrap_or_else(|| "Docker daemon 不可用".to_string()),
                ),
            },
        }
    }

    /// 成功结果缓存 15 分钟，失败结果只缓存 3 秒；锁覆盖探测过程，并发请求只探测一次。
    async fn probe_cached(&self, client: &DockerClient) -> DockerStatus {
        let mut cache = self.docker_probe.lock().await;
        if let Some((at, status)) = cache.as_ref() {
            let ttl = if status.available {
                DOCKER_OK_TTL
            } else {
                DOCKER_FAIL_TTL
            };
            if at.elapsed() < ttl {
                return status.clone();
            }
        }
        let status = docker::probe(client).await;
        *cache = Some((Instant::now(), status.clone()));
        status
    }
}
