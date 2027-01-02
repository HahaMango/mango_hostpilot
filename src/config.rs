use serde::Deserialize;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub const PASSWORD_PLACEHOLDER: &str = "$2b$12$REPLACE_ME";
pub const MAX_SESSION_TTL_HOURS: u64 = 8760;

const MINIMAL_CONFIG: &str = r#"listen = "127.0.0.1:8080"
username = "admin"
password_hash = ""
nginx_config_path = "/etc/nginx/nginx.conf"
acme_path = "/root/.acme.sh"
"#;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_username")]
    pub username: String,
    #[serde(default)]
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
    #[serde(default)]
    pub cookie_secure: bool,
    #[serde(default = "default_nginx_config_path")]
    pub nginx_config_path: String,
    /// acme.sh 所在目录（acme home）
    #[serde(default = "default_acme_path")]
    pub acme_path: String,
    /// 首次注册 ACME 账户使用的邮箱，留空使用 acme.sh 默认
    #[serde(default)]
    pub acme_account_email: String,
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

fn default_nginx_config_path() -> String {
    "/etc/nginx/nginx.conf".to_string()
}

fn default_acme_path() -> String {
    "/root/.acme.sh".to_string()
}

pub fn validate_acme_path(value: &str) -> Result<(), String> {
    if value.trim().is_empty()
        || !Path::new(value).is_absolute()
        || value.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("配置项 acme_path 必须是绝对路径且不能包含空白或控制字符".to_string());
    }
    Ok(())
}

pub fn validate_account_email(value: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(());
    }
    if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("账户邮箱格式无效".to_string());
    }
    let Some((local, domain)) = value.split_once('@') else {
        return Err("账户邮箱格式无效".to_string());
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') || !domain.contains('.') {
        return Err("账户邮箱格式无效".to_string());
    }
    if domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
        return Err("账户邮箱格式无效".to_string());
    }
    Ok(())
}

pub fn default_config_path() -> Result<PathBuf, String> {
    let dir = std::env::current_dir()
        .map_err(|e| format!("无法确定当前工作目录: {e}；请使用 --config 指定配置文件路径"))?;
    Ok(dir.join("config.toml"))
}

pub fn resolve_path(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    match explicit {
        Some(path) => Ok(path),
        None => default_config_path(),
    }
}

pub fn ensure_exists(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "无法创建配置文件所在目录 {}: {e}；目标目录可能不可写，请使用 --config 指定可写路径",
                parent.display()
            )
        })?;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(mut file) => {
            use std::io::Write;
            file.write_all(MINIMAL_CONFIG.as_bytes())
                .and_then(|_| file.sync_all())
                .map_err(|e| {
                    format!(
                        "无法写入配置文件 {}: {e}；目标目录可能不可写，请使用 --config 指定可写路径",
                        path.display()
                    )
                })?;
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(format!(
            "无法创建配置文件 {}: {e}；目标目录可能不可写，请使用 --config 指定可写路径",
            path.display()
        )),
    }
}

pub fn write_password_hash(path: &Path, hash: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("无法读取配置文件 {}: {e}", path.display()))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("配置文件解析失败 {}: {e}", path.display()))?;
    doc["password_hash"] = toml_edit::value(hash);
    write_atomic(path, doc.to_string().as_bytes())
}

#[allow(clippy::too_many_arguments)]
pub fn write_runtime_settings(
    path: &Path,
    cookie_secure: Option<bool>,
    session_ttl_hours: Option<u64>,
    nginx_config_path: Option<String>,
    acme_path: Option<String>,
    acme_account_email: Option<String>,
) -> Result<(), String> {
    if cookie_secure.is_none()
        && session_ttl_hours.is_none()
        && nginx_config_path.is_none()
        && acme_path.is_none()
        && acme_account_email.is_none()
    {
        return Err("至少需要提供一个可修改的配置项".to_string());
    }
    if session_ttl_hours.is_some_and(|hours| !(1..=MAX_SESSION_TTL_HOURS).contains(&hours)) {
        return Err(format!(
            "配置项 session_ttl_hours 必须在 1 到 {MAX_SESSION_TTL_HOURS} 之间"
        ));
    }
    if let Some(value) = nginx_config_path.as_deref()
        && (value.trim().is_empty() || !Path::new(value).is_absolute())
    {
        return Err("配置项 nginx_config_path 必须是非空绝对路径".to_string());
    }
    if let Some(value) = acme_path.as_deref() {
        validate_acme_path(value)?;
        if !Path::new(value).is_dir() {
            return Err("配置项 acme_path 指向的目录不存在或不是目录".to_string());
        }
    }
    if let Some(value) = acme_account_email.as_deref() {
        validate_account_email(value)?;
    }

    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("无法读取配置文件 {}: {e}", path.display()))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("配置文件解析失败 {}: {e}", path.display()))?;
    if let Some(value) = cookie_secure {
        doc["cookie_secure"] = toml_edit::value(value);
    }
    if let Some(value) = session_ttl_hours {
        doc["session_ttl_hours"] = toml_edit::value(value as i64);
    }
    if let Some(value) = nginx_config_path {
        doc["nginx_config_path"] = toml_edit::value(value);
    }
    if let Some(value) = acme_path {
        doc["acme_path"] = toml_edit::value(value);
    }
    if let Some(value) = acme_account_email {
        let value = value.trim();
        if value.is_empty() {
            doc.remove("acme_account_email");
        } else {
            doc["acme_account_email"] = toml_edit::value(value);
        }
    }
    write_atomic(path, doc.to_string().as_bytes())
}

fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("无效的配置文件路径 {}", path.display()))?;
    let existing_mode = std::fs::metadata(path).ok().map(|m| m.permissions().mode());

    let mut created = None;
    for attempt in 0..100u32 {
        let candidate = parent.join(format!(
            ".{}.tmp.{}.{}",
            file_name.to_string_lossy(),
            std::process::id(),
            attempt
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&candidate)
        {
            Ok(file) => {
                created = Some((candidate, file));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(write_error(path, &e)),
        }
    }
    let (tmp_path, mut file) =
        created.ok_or_else(|| format!("无法在 {} 创建临时文件", parent.display()))?;

    let written = (|| -> Result<(), String> {
        file.write_all(contents)
            .map_err(|e| write_error(path, &e))?;
        file.sync_all().map_err(|e| write_error(path, &e))?;
        if let Some(mode) = existing_mode {
            file.set_permissions(std::fs::Permissions::from_mode(mode))
                .map_err(|e| write_error(path, &e))?;
        }
        Ok(())
    })();
    drop(file);

    let result =
        written.and_then(|_| std::fs::rename(&tmp_path, path).map_err(|e| write_error(path, &e)));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    result
}

fn write_error(path: &Path, err: &std::io::Error) -> String {
    format!(
        "无法写入配置文件 {}: {err}；目标目录不可写时请使用 --config 指定可写路径",
        path.display()
    )
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("无法读取配置文件 {}: {e}", path.display()))?;
        let config: Config = toml::from_str(&text).map_err(|e| format!("配置文件解析失败: {e}"))?;
        config.validate()?;
        Ok(config)
    }

    /// 返回 Ok(false) 表示口令尚未设置（缺失、空串或示例占位符）。
    pub fn password_is_set(&self) -> Result<bool, String> {
        let hash = self.password_hash.trim();
        if hash.is_empty() || hash == PASSWORD_PLACEHOLDER {
            return Ok(false);
        }
        hash.parse::<bcrypt::HashParts>().map_err(|e| {
            format!("配置项 password_hash 不是合法的 bcrypt 散列（{e}），请用 `hostpilot hash-password` 设置口令")
        })?;
        Ok(true)
    }

    pub fn validate(&self) -> Result<(), String> {
        self.password_is_set()?;
        if self.username.trim().is_empty() {
            return Err("配置项 username 不能为空".to_string());
        }
        if !(1..=MAX_SESSION_TTL_HOURS).contains(&self.session_ttl_hours) {
            return Err(format!(
                "配置项 session_ttl_hours 必须在 1 到 {MAX_SESSION_TTL_HOURS} 之间"
            ));
        }
        if self.docker_request_timeout_secs == 0 {
            return Err("配置项 docker_request_timeout_secs 必须大于 0".to_string());
        }
        if self.nginx_config_path.trim().is_empty()
            || !Path::new(&self.nginx_config_path).is_absolute()
        {
            return Err("配置项 nginx_config_path 必须是非空绝对路径".to_string());
        }
        validate_acme_path(&self.acme_path)?;
        validate_account_email(&self.acme_account_email)?;
        Ok(())
    }
}
