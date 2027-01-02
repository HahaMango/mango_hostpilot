pub mod certs;
pub mod dns;
pub mod exec;
pub mod tasks;

use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

pub const MAX_DOMAINS: usize = 20;
pub const TASK_TIMEOUT_SECS: u64 = 15 * 60;
pub const SHORT_COMMAND_TIMEOUT_SECS: u64 = 120;

pub fn is_available(home: &Path) -> bool {
    let Ok(home_meta) = std::fs::metadata(home) else {
        return false;
    };
    if !home_meta.is_dir() {
        return false;
    }
    let script_ok = std::fs::metadata(home.join("acme.sh"))
        .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0));
    script_ok && home.join("account.conf").is_file() && home.join("dnsapi").is_dir()
}

pub fn parse_domains(domains: &[String]) -> Result<Vec<String>, String> {
    if domains.is_empty() {
        return Err("请至少填写一个域名".to_string());
    }
    if domains.len() > MAX_DOMAINS {
        return Err(format!("域名数量不能超过 {MAX_DOMAINS} 个"));
    }
    let mut result = Vec::new();
    for raw in domains {
        let domain = raw.trim().to_lowercase();
        validate_domain(&domain)?;
        if !result.contains(&domain) {
            result.push(domain);
        }
    }
    Ok(result)
}

pub fn validate_domain(domain: &str) -> Result<(), String> {
    if domain.is_empty() {
        return Err("域名不能为空".to_string());
    }
    if domain.len() > 253 {
        return Err(format!("域名过长: {domain}"));
    }
    let host = domain.strip_prefix("*.").unwrap_or(domain);
    if host != domain && (host.is_empty() || host.contains('*')) {
        return Err(format!("通配符域名格式无效: {domain}"));
    }
    if host.contains('*') {
        return Err(format!("通配符只能位于最左侧标签: {domain}"));
    }
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(format!("域名格式无效: {domain}"));
        }
        if !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(format!("域名包含非法字符: {domain}"));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(format!("域名标签格式无效: {domain}"));
        }
    }
    Ok(())
}

pub fn validate_key_type(key_type: &str) -> Result<(), String> {
    match key_type {
        "ec-384" | "ec-521" | "2048" | "3072" | "4096" => Ok(()),
        _ => Err("不支持的密钥类型，可选 ec-384、2048 等".to_string()),
    }
}

pub fn validate_install_path(home: &Path, value: &str, label: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("{label}不能为空"));
    }
    if value.chars().any(|c| c.is_control()) {
        return Err(format!("{label}包含非法字符"));
    }
    let path = Path::new(value);
    if !path.is_absolute() {
        return Err(format!("{label}必须是绝对路径"));
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => normalized.push("/"),
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(format!("{label}不能包含 .. 路径"));
            }
            Component::Prefix(_) => {}
        }
    }
    let home_normalized = lexical_normalize(home);
    if normalized.starts_with(&home_normalized) {
        return Err(format!("{label}不能指向 acme.sh 目录内部"));
    }
    let home_canonical = std::fs::canonicalize(home).unwrap_or(home_normalized);
    if let Ok(canonical) = std::fs::canonicalize(&normalized) {
        if canonical.starts_with(&home_canonical) {
            return Err(format!("{label}不能指向 acme.sh 目录内部"));
        }
        let meta =
            std::fs::metadata(&canonical).map_err(|error| format!("无法检查{label}: {error}"))?;
        if !meta.is_file() {
            return Err(format!("{label}目标不是普通文件"));
        }
    } else {
        if let Ok(home_meta) = std::fs::symlink_metadata(&normalized)
            && home_meta.file_type().is_symlink()
        {
            return Err(format!("{label}目标不能是符号链接"));
        }
        if let Some(parent) = normalized.parent() {
            if let Ok(parent_canonical) = std::fs::canonicalize(parent) {
                if parent_canonical.starts_with(&home_canonical) {
                    return Err(format!("{label}不能指向 acme.sh 目录内部"));
                }
                if !parent_canonical.is_dir() {
                    return Err(format!("{label}所在目录无效"));
                }
            }
            if parent.exists() && !parent.is_dir() {
                return Err(format!("{label}所在路径不是目录"));
            }
        }
    }
    Ok(())
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => out.push("/"),
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Prefix(_) => {}
        }
    }
    out
}

