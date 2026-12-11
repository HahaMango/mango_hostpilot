use crate::errors::AppError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

pub const FILE_NAME: &str = "watchlist.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WatchKind {
    Systemd,
    Docker,
}

impl WatchKind {
    pub fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "systemd" => Ok(Self::Systemd),
            "docker" => Ok(Self::Docker),
            _ => Err(AppError::bad_request(
                "关注类型非法，仅支持 systemd 或 docker",
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Systemd => "systemd",
            Self::Docker => "docker",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchItem {
    pub kind: WatchKind,
    pub key: String,
    pub name: String,
    pub description: String,
    pub added_at: String,
}

pub fn path_for(config_path: &Path) -> PathBuf {
    let dir = config_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    dir.join(FILE_NAME)
}

pub fn check_writable(path: &Path) -> Result<(), String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let probe = dir.join(format!(".hostpilot-probe-{}", std::process::id()));
    std::fs::File::create(&probe)
        .and_then(|_| std::fs::remove_file(&probe))
        .map_err(|e| format!("配置目录 {} 不可写，无法保存关注数据: {e}", dir.display()))
}

pub fn load(path: &Path) -> Vec<WatchItem> {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(items) => items,
            Err(e) => {
                tracing::warn!(
                    "关注数据文件 {} 解析失败，以空列表启动，原文件保持不变: {e}",
                    path.display()
                );
                Vec::new()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            tracing::warn!("无法读取关注数据文件 {}: {e}", path.display());
            Vec::new()
        }
    }
}

pub async fn save(path: &Path, items: &[WatchItem]) -> Result<(), AppError> {
    let data = serde_json::to_vec_pretty(items)
        .map_err(|e| AppError::internal(format!("序列化关注数据失败: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    let write = async {
        let mut file = tokio::fs::File::create(&tmp).await?;
        file.write_all(&data).await?;
        file.sync_all().await?;
        drop(file);
        tokio::fs::rename(&tmp, path).await
    };
    write
        .await
        .map_err(|e| AppError::internal(format!("保存关注数据失败: {e}")))
}
