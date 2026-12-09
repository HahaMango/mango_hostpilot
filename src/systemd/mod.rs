use crate::errors::AppError;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use tokio::process::Command;

#[derive(Clone)]
pub struct Systemd {
    major: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub time: String,
    pub source: String,
    pub message: String,
}

pub const MAX_LOG_LINES: u32 = 2000;

impl Systemd {
    pub async fn detect() -> Self {
        let major = match Command::new("systemctl").arg("--version").output().await {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                text.lines()
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .nth(1)
                    .and_then(|value| value.parse::<u32>().ok())
                    .unwrap_or(0)
            }
            _ => 0,
        };
        Self { major }
    }

    pub fn major(&self) -> u32 {
        self.major
    }

    pub fn available(&self) -> bool {
        self.major > 0
    }

    fn supports_json(&self) -> bool {
        self.major >= 253
    }

    pub fn validate_unit(name: &str) -> Result<(), AppError> {
        if name.is_empty() || name.len() > 256 {
            return Err(AppError::bad_request("单元名长度非法"));
        }
        let valid = name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'.' | b'@' | b'-'));
        if !valid {
            return Err(AppError::bad_request(
                "单元名包含非法字符，仅允许字母、数字与 :_.@-",
            ));
        }
        Ok(())
    }

    async fn run(&self, args: &[&str]) -> Result<String, AppError> {
        let output = Command::new("systemctl")
            .args(args)
            .output()
            .await
            .map_err(|e| AppError::bad_gateway(format!("无法执行 systemctl: {e}")))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let code = output.status.code().unwrap_or(-1);
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(AppError::bad_gateway(format!(
                "systemctl {} 失败（退出码 {code}）",
                args.join(" ")
            ))
            .with_detail(stderr))
        }
    }

    async fn unit_file_states(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let mut args: Vec<String> = vec!["list-unit-files".into(), "--no-pager".into()];
        if self.supports_json() {
            args.push("--output=json".into());
        } else {
            args.push("--no-legend".into());
            args.push("--plain".into());
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let Ok(text) = self.run(&refs).await else {
            return map;
        };
        if self.supports_json() {
            if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) {
                for item in items {
                    if let (Some(unit), Some(state)) = (
                        item.get("unit_file").and_then(Value::as_str),
                        item.get("state").and_then(Value::as_str),
                    ) {
                        map.insert(unit.to_string(), state.to_string());
                    }
                }
            }
            return map;
        }
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(unit), Some(state)) = (parts.next(), parts.next()) {
                map.insert(unit.to_string(), state.to_string());
            }
        }
        map
    }

    const UNIT_TYPES: [&'static str; 11] = [
        "service",
        "socket",
        "timer",
        "mount",
        "automount",
        "swap",
        "path",
        "slice",
        "scope",
        "target",
        "device",
    ];

    /// 批量读取单元文件路径。`systemctl show` 失败时返回空映射，调用方按“无单元文件”处理。
    async fn fragment_paths(&self) -> HashMap<String, String> {
        let patterns: Vec<String> = Self::UNIT_TYPES
            .iter()
            .map(|unit_type| format!("*.{unit_type}"))
            .collect();
        let mut args: Vec<&str> = vec![
            "show",
            "--all",
            "--no-pager",
            "--property=Id,FragmentPath",
            "--",
        ];
        args.extend(patterns.iter().map(String::as_str));
        let Ok(output) = Command::new("systemctl").args(&args).output().await else {
            return HashMap::new();
        };
        if !output.status.success() {
            return HashMap::new();
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut map = HashMap::new();
        let mut current: Option<&str> = None;
        for line in text.lines() {
            if line.trim().is_empty() {
                current = None;
                continue;
            }
            if let Some(id) = line.strip_prefix("Id=") {
                current = Some(id);
            } else if let Some(path) = line.strip_prefix("FragmentPath=")
                && let Some(id) = current
                && !path.is_empty()
            {
                map.insert(id.to_string(), path.to_string());
            }
        }
        map
    }

    fn classify_origin(name: &str, load: &str, fragment_path: &str) -> &'static str {
        if matches!(load, "not-found" | "masked") || fragment_path.is_empty() {
            return "none";
        }
        // snapd 会把挂载单元与应用程序单元写进 /etc，仍属系统托管
        if name.starts_with("snap.") || name.starts_with("snap-") {
            return "vendor";
        }
        if fragment_path.starts_with("/run/") {
            "runtime"
        } else if fragment_path.starts_with("/usr/lib/systemd/")
            || fragment_path.starts_with("/lib/systemd/")
        {
            "vendor"
        } else {
            "local"
        }
    }

    pub async fn units(
        &self,
        unit_type: Option<&str>,
        state: Option<&str>,
        q: Option<&str>,
    ) -> Result<Vec<Value>, AppError> {
        self.units_with_source(unit_type, state, q, true).await
    }

    async fn units_with_source(
        &self,
        unit_type: Option<&str>,
        state: Option<&str>,
        q: Option<&str>,
        with_source: bool,
    ) -> Result<Vec<Value>, AppError> {
        let mut owned: Vec<String> = vec!["list-units".into(), "--all".into(), "--no-pager".into()];
        if self.supports_json() {
            owned.push("--output=json".into());
        } else {
            owned.push("--plain".into());
            owned.push("--no-legend".into());
        }
        if let Some(unit_type) = unit_type.filter(|value| !value.is_empty()) {
            owned.push(format!("--type={unit_type}"));
        }
        if let Some(state) = state.filter(|value| !value.is_empty()) {
            owned.push(format!("--state={state}"));
        }
        let args: Vec<&str> = owned.iter().map(String::as_str).collect();
        let text = self.run(&args).await?;
        let states = self.unit_file_states().await;
        let paths = if with_source {
            self.fragment_paths().await
        } else {
            HashMap::new()
        };

        let keyword = q.unwrap_or_default().to_lowercase();
        let mut units: Vec<Value> = Vec::new();

        if self.supports_json() {
            if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) {
                for item in items {
                    let name = item.get("unit").and_then(Value::as_str).unwrap_or_default();
                    let description = item
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if !keyword.is_empty()
                        && !name.to_lowercase().contains(&keyword)
                        && !description.to_lowercase().contains(&keyword)
                    {
                        continue;
                    }
                    let fragment_path = paths.get(name).cloned().unwrap_or_default();
                    let load = item.get("load").and_then(Value::as_str).unwrap_or_default();
                    units.push(json!({
                        "name": name,
                        "load": load,
                        "active": item.get("active").and_then(Value::as_str).unwrap_or_default(),
                        "sub": item.get("sub").and_then(Value::as_str).unwrap_or_default(),
                        "description": description,
                        "unit_file_state": states.get(name).cloned().unwrap_or_default(),
                        "fragment_path": fragment_path,
                        "origin": Self::classify_origin(name, load, &fragment_path),
                    }));
                }
            }
        } else {
            for line in text.lines() {
                let line = line.trim_start_matches(['●', '*', ' ']).trim();
                if line.is_empty() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let (Some(name), Some(load), Some(active), Some(sub)) =
                    (parts.next(), parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                let description = parts.collect::<Vec<_>>().join(" ");
                if !keyword.is_empty()
                    && !name.to_lowercase().contains(&keyword)
                    && !description.to_lowercase().contains(&keyword)
                {
                    continue;
                }
                let fragment_path = paths.get(name).cloned().unwrap_or_default();
                units.push(json!({
                    "name": name,
                    "load": load,
                    "active": active,
                    "sub": sub,
                    "description": description,
                    "unit_file_state": states.get(name).cloned().unwrap_or_default(),
                    "fragment_path": fragment_path,
                    "origin": Self::classify_origin(name, load, &fragment_path),
                }));
            }
        }

        let loaded: HashSet<String> = units
            .iter()
            .filter_map(|unit| unit.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        let wanted_state = state.filter(|value| !value.is_empty());
        for (name, file_state) in &states {
            if loaded.contains(name) || name.contains("@.") {
                continue;
            }
            if let Some(unit_type) = unit_type.filter(|value| !value.is_empty())
                && !name.ends_with(&format!(".{unit_type}"))
            {
                continue;
            }
            if !keyword.is_empty() && !name.to_lowercase().contains(&keyword) {
                continue;
            }
            let load = if file_state == "masked" {
                "masked"
            } else {
                "not-loaded"
            };
            if let Some(wanted) = wanted_state
                && !matches!(wanted, "inactive" | "dead")
                && wanted != load
            {
                continue;
            }
            let fragment_path = paths.get(name).cloned().unwrap_or_default();
            let origin = if fragment_path.is_empty() {
                "local"
            } else {
                Self::classify_origin(name, "loaded", &fragment_path)
            };
            units.push(json!({
                "name": name,
                "load": load,
                "active": "inactive",
                "sub": "dead",
                "description": "",
                "unit_file_state": file_state,
                "fragment_path": fragment_path,
                "origin": origin,
            }));
        }
        units.sort_by(|a, b| {
            a.get("name")
                .and_then(Value::as_str)
                .cmp(&b.get("name").and_then(Value::as_str))
        });
        Ok(units)
    }

    pub async fn show(&self, name: &str) -> Result<Value, AppError> {
        Self::validate_unit(name)?;
        let text = self
            .run(&["show", name, "--no-pager", "--no-legend"])
            .await?;
        let mut props: HashMap<&str, &str> = HashMap::new();
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                props.insert(key, value);
            }
        }
        if props.get("LoadState").copied().unwrap_or_default() == "not-found" {
            return Err(AppError::not_found(format!("未找到单元 {name}")));
        }
        let get = |key: &str| props.get(key).copied().unwrap_or_default().to_string();
        Ok(json!({
            "name": name,
            "description": get("Description"),
            "load_state": get("LoadState"),
            "active_state": get("ActiveState"),
            "sub_state": get("SubState"),
            "unit_file_state": get("UnitFileState"),
            "main_pid": get("MainPID"),
            "exec_main_start_timestamp": get("ExecMainStartTimestamp"),
            "active_enter_timestamp": get("ActiveEnterTimestamp"),
            "memory_current": get("MemoryCurrent"),
            "tasks_current": get("TasksCurrent"),
            "fragment_path": get("FragmentPath"),
        }))
    }

    pub async fn action(&self, name: &str, verb: &str) -> Result<Value, AppError> {
        Self::validate_unit(name)?;
        let allowed = ["start", "stop", "restart", "reload"];
        if !allowed.contains(&verb) {
            return Err(AppError::bad_request(format!("不支持的操作 {verb}")));
        }
        self.run(&[verb, name, "--no-pager"]).await?;
        self.show(name).await
    }

    pub async fn set_enabled(
        &self,
        name: &str,
        enabled: bool,
        now: bool,
    ) -> Result<Value, AppError> {
        Self::validate_unit(name)?;
        let verb = if enabled { "enable" } else { "disable" };
        let mut args = vec![verb, name, "--no-pager"];
        if now {
            args.push("--now");
        }
        self.run(&args).await?;
        self.show(name).await
    }

    pub async fn summary(&self) -> Result<Value, AppError> {
        let units = self.units_with_source(None, None, None, false).await?;
        let failed = units
            .iter()
            .filter(|unit| unit.get("active").and_then(Value::as_str) == Some("failed"))
            .count();
        Ok(json!({ "failed": failed, "total": units.len() }))
    }

    pub async fn history(&self, name: &str, lines: u32) -> Result<(Vec<LogEntry>, bool), AppError> {
        Self::validate_unit(name)?;
        let requested = lines.max(1);
        let truncated = requested > MAX_LOG_LINES;
        let effective = requested.min(MAX_LOG_LINES);
        let output = Command::new("journalctl")
            .args([
                "-u",
                name,
                "-o",
                "json",
                "-n",
                &effective.to_string(),
                "--no-pager",
            ])
            .output()
            .await
            .map_err(|e| AppError::bad_gateway(format!("无法执行 journalctl: {e}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(AppError::bad_gateway("读取 journalctl 日志失败").with_detail(stderr));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let entries = text.lines().filter_map(parse_journal_line).collect();
        Ok((entries, truncated))
    }
}

pub fn stream_args(name: &str) -> Vec<String> {
    vec![
        "-u".into(),
        name.into(),
        "-f".into(),
        "-o".into(),
        "json".into(),
        "-n".into(),
        "100".into(),
        "--no-pager".into(),
    ]
}

fn strip_ansi_csi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn parse_journal_line(line: &str) -> Option<LogEntry> {
    let value: Value = serde_json::from_str(line).ok()?;
    let raw = match value.get("MESSAGE") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(bytes)) => {
            let bytes: Vec<u8> = bytes
                .iter()
                .filter_map(Value::as_u64)
                .map(|byte| byte as u8)
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        }
        _ => String::new(),
    };
    let message = strip_ansi_csi(&raw);
    let time = value
        .get("__REALTIME_TIMESTAMP")
        .and_then(Value::as_str)
        .and_then(|micros| micros.parse::<i64>().ok())
        .and_then(|micros| {
            let beijing = chrono::FixedOffset::east_opt(8 * 3600)?;
            chrono::DateTime::from_timestamp_micros(micros).map(|dt| {
                dt.with_timezone(&beijing)
                    .format("%Y-%m-%d %H:%M:%S%.3f")
                    .to_string()
            })
        })
        .unwrap_or_default();
    let source = value
        .get("SYSLOG_IDENTIFIER")
        .or_else(|| value.get("_SYSTEMD_UNIT"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Some(LogEntry {
        time,
        source,
        message,
    })
}
