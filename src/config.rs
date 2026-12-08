use serde::Deserialize;
use std::path::Path;

pub const DEFAULT_CONFIG_PATH: &str = "/etc/hostpilot/config.toml";

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_username")]
    pub username: String,
    pub password_hash: String,
    #[serde(default = "default_session_ttl_hours")]
    pub session_ttl_hours: u64,
    #[serde(default = "default_docker_socket")]
    pub docker_socket: String,
    /// Docker API 版本；默认 1.45，兼容 Docker 24+，过新的版本会被旧 daemon 拒绝
    #[serde(default = "default_docker_api_version")]
    pub docker_api_version: String,
    /// 单次 Docker 请求超时（秒），只覆盖到收到响应头之前，不会截断日志流
    #[serde(default = "default_docker_request_timeout_secs")]
    pub docker_request_timeout_secs: u64,
    /// Docker 可用性探测间隔（秒）
    #[serde(default = "default_docker_probe_interval_secs")]
    pub docker_probe_interval_secs: u64,
    /// 单次 Docker 探测超时（毫秒）
    #[serde(default = "default_docker_probe_timeout_ms")]
    pub docker_probe_timeout_ms: u64,
    #[serde(default)]
    pub cookie_secure: bool,
}

fn default_listen() -> String {
    "127.0.0.1:8080".to_string()
}

fn default_username() -> String {
    "admin".to_string()
}

fn default_session_ttl_hours() -> u64 {
    12
}

fn default_docker_socket() -> String {
    "/var/run/docker.sock".to_string()
}

fn default_docker_api_version() -> String {
    "1.45".to_string()
}

fn default_docker_request_timeout_secs() -> u64 {
    15
}

fn default_docker_probe_interval_secs() -> u64 {
    10
}

fn default_docker_probe_timeout_ms() -> u64 {
    1500
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("无法读取配置文件 {}: {e}", path.display()))?;
        let config: Config = toml::from_str(&text).map_err(|e| format!("配置文件解析失败: {e}"))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        argon2::password_hash::phc::PasswordHash::new(&self.password_hash).map_err(|e| {
            format!("配置项 password_hash 不是合法的 Argon2 散列（{e}），请用 `hostpilot hash-password` 生成")
        })?;
        if self.username.trim().is_empty() {
            return Err("配置项 username 不能为空".to_string());
        }
        if self.docker_request_timeout_secs == 0 {
            return Err("配置项 docker_request_timeout_secs 必须大于 0".to_string());
        }
        if self.docker_probe_interval_secs == 0 {
            return Err("配置项 docker_probe_interval_secs 必须大于 0".to_string());
        }
        if self.docker_probe_timeout_ms == 0 {
            return Err("配置项 docker_probe_timeout_ms 必须大于 0".to_string());
        }
        Ok(())
    }
}
