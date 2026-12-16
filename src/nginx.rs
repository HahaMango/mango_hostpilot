use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub const MAX_CONFIG_BYTES: usize = 1024 * 1024;

pub fn read_config(path: &Path) -> Result<String, String> {
    let path = resolve_config_file(path)?;
    let file = std::fs::File::open(&path)
        .map_err(|error| format!("无法读取 Nginx 配置文件 {}: {error}", path.display()))?;
    let mut bytes = Vec::with_capacity(MAX_CONFIG_BYTES.min(64 * 1024));
    file.take((MAX_CONFIG_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("无法读取 Nginx 配置文件 {}: {error}", path.display()))?;
    if bytes.len() > MAX_CONFIG_BYTES {
        return Err("Nginx 配置文件超过 1 MiB，无法在页面中编辑".to_string());
    }
    String::from_utf8(bytes).map_err(|_| "Nginx 配置文件不是有效的 UTF-8 文本".to_string())
}

pub fn write_config(path: &Path, contents: &[u8]) -> Result<(), String> {
    if contents.len() > MAX_CONFIG_BYTES {
        return Err("配置内容超过 1 MiB，无法保存".to_string());
    }

    let path = resolve_config_file(path)?;
    let metadata = std::fs::metadata(&path)
        .map_err(|error| format!("无法读取 Nginx 配置文件属性 {}: {error}", path.display()))?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("无效的 Nginx 配置文件路径 {}", path.display()))?;

    let mut created = None;
    for attempt in 0..100u32 {
        let candidate = parent.join(format!(
            ".{}.hostpilot.{}.{}.tmp",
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
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!("无法创建 Nginx 配置临时文件: {error}"));
            }
        }
    }
    let (temporary_path, mut file) =
        created.ok_or_else(|| format!("无法在 {} 创建临时文件", parent.display()))?;

    let written = (|| -> Result<(), String> {
        file.write_all(contents)
            .map_err(|error| format!("无法写入 Nginx 配置临时文件: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("无法同步 Nginx 配置临时文件: {error}"))?;
        file.set_permissions(std::fs::Permissions::from_mode(
            metadata.permissions().mode() & 0o7777,
        ))
        .map_err(|error| format!("无法保留 Nginx 配置文件权限: {error}"))?;
        Ok(())
    })();
    drop(file);

    let result = written.and_then(|()| {
        std::fs::rename(&temporary_path, &path)
            .map_err(|error| format!("无法替换 Nginx 配置文件 {}: {error}", path.display()))?;
        if let Ok(directory) = std::fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary_path);
    }
    result
}

fn resolve_config_file(path: &Path) -> Result<PathBuf, String> {
    let resolved = std::fs::canonicalize(path)
        .map_err(|error| format!("Nginx 配置文件不存在或无法访问 {}: {error}", path.display()))?;
    let metadata = std::fs::metadata(&resolved).map_err(|error| {
        format!(
            "无法读取 Nginx 配置文件属性 {}: {error}",
            resolved.display()
        )
    })?;
    if !metadata.is_file() {
        return Err(format!(
            "Nginx 配置路径不是普通文件: {}",
            resolved.display()
        ));
    }
    Ok(resolved)
}
