use crate::errors::AppError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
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

    pub fn validate_unit_type(unit_type: Option<&str>) -> Result<&str, AppError> {
        match unit_type {
            Some(value) if Self::UNIT_TYPES.contains(&value) => Ok(value),
            _ => Err(AppError::bad_request("单元类型非法，请选择支持的类型")),
        }
    }

    pub fn validate_unit_state(state: Option<&str>) -> Result<&str, AppError> {
        match state {
            Some(value) if matches!(value, "active" | "inactive" | "failed") => Ok(value),
            _ => Err(AppError::bad_request(
                "单元状态非法，请选择 active、inactive 或 failed",
            )),
        }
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

    async fn unit_file_states(&self, unit_type: &str) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let mut args: Vec<String> = vec![
            "list-unit-files".into(),
            "--no-pager".into(),
            format!("--type={unit_type}"),
        ];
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

    pub async fn units(
        &self,
        unit_type: &str,
        state: &str,
        q: Option<&str>,
    ) -> Result<Vec<Value>, AppError> {
        let mut owned: Vec<String> = vec![
            "list-units".into(),
            "--all".into(),
            "--no-pager".into(),
            format!("--type={unit_type}"),
            format!("--state={state}"),
        ];
        if self.supports_json() {
            owned.push("--output=json".into());
        } else {
            owned.push("--plain".into());
            owned.push("--no-legend".into());
        }
        let args: Vec<&str> = owned.iter().map(String::as_str).collect();
        let text = self.run(&args).await?;
        let states = self.unit_file_states(unit_type).await;

        let mut rows: Vec<(String, String, String, String, String)> = Vec::new();
        if self.supports_json() {
            if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) {
                for item in items {
                    let field = |key: &str| {
                        item.get(key)
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string()
                    };
                    rows.push((
                        field("unit"),
                        field("load"),
                        field("active"),
                        field("sub"),
                        field("description"),
                    ));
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
                rows.push((
                    name.to_string(),
                    load.to_string(),
                    active.to_string(),
                    sub.to_string(),
                    description,
                ));
            }
        }

        let keyword = q.unwrap_or_default().to_lowercase();
        let mut units: Vec<Value> = Vec::new();
        let mut loaded: HashSet<String> = HashSet::new();

        for (name, load, active, sub, description) in rows {
            loaded.insert(name.clone());
            if !keyword.is_empty()
                && !name.to_lowercase().contains(&keyword)
                && !description.to_lowercase().contains(&keyword)
            {
                continue;
            }
            units.push(json!({
                "name": name,
                "load": load,
                "active": active,
                "sub": sub,
                "description": description,
                "unit_file_state": states.get(&name).cloned().unwrap_or_default(),
            }));
        }

        for (name, file_state) in &states {
            if loaded.contains(name) || name.contains("@.") {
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
            if !matches!(state, "inactive" | "dead") && state != load {
                continue;
            }
            units.push(json!({
                "name": name,
                "load": load,
                "active": "inactive",
                "sub": "dead",
                "description": "",
                "unit_file_state": file_state,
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
        let text = self
            .run(&[
                "list-units",
                "--state=failed",
                "--no-legend",
                "--plain",
                "--no-pager",
            ])
            .await?;
        let failed = text.lines().filter(|line| !line.trim().is_empty()).count();
        Ok(json!({ "failed": failed }))
    }

    /// `before` 为上一页最早一行的 `__CURSOR`；为空时返回当天最后 `limit` 行。
    pub async fn history(
        &self,
        name: &str,
        since: chrono::DateTime<chrono::Local>,
        until: chrono::DateTime<chrono::Local>,
        before: Option<&str>,
        limit: usize,
    ) -> Result<LogPage, AppError> {
        Self::validate_unit(name)?;
        let mut args = vec![
            "-u".to_string(),
            name.to_string(),
            "-o".into(),
            "json".into(),
            "-r".into(),
            "-n".into(),
            (limit + 2).to_string(),
            "--no-pager".into(),
        ];
        match before {
            Some(cursor) => args.push(format!("--cursor={cursor}")),
            None => {
                args.push("--since".into());
                args.push(format!("@{}", since.timestamp()));
                args.push("--until".into());
                args.push(format!("@{}", until.timestamp()));
            }
        }
        let mut child = Command::new("journalctl")
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| AppError::bad_gateway(format!("无法执行 journalctl: {e}")))?;
        let mut stderr_pipe = child.stderr.take();
        let stderr_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Some(pipe) = stderr_pipe.as_mut() {
                let _ = pipe.read_to_end(&mut buf).await;
            }
            buf
        });
        let stdout = child.stdout.take().expect("stdout 已配置为 piped");
        let mut lines = BufReader::new(stdout).lines();
        let mut newest_first: Vec<(String, i64, LogEntry)> = Vec::with_capacity(limit + 2);
        while let Some(line) = lines
            .next_line()
            .await
            .map_err(|e| AppError::bad_gateway(format!("读取 journalctl 输出失败: {e}")))?
        {
            if let Some(item) = parse_journal_line(&line) {
                newest_first.push(item);
            }
        }
        let status = child
            .wait()
            .await
            .map_err(|e| AppError::bad_gateway(format!("等待 journalctl 失败: {e}")))?;
        let stderr = stderr_task.await.unwrap_or_default();
        if !status.success() {
            let stderr = String::from_utf8_lossy(&stderr).trim().to_string();
            return Err(AppError::bad_gateway("读取 journalctl 日志失败").with_detail(stderr));
        }
        if before.is_some()
            && newest_first
                .first()
                .is_some_and(|(cursor, _, _)| Some(cursor.as_str()) == before)
        {
            newest_first.remove(0);
        }
        let since_micros = since.timestamp_micros();
        let reached_start = match newest_first
            .iter()
            .position(|(_, micros, _)| *micros < since_micros)
        {
            Some(index) => {
                newest_first.truncate(index);
                true
            }
            None => false,
        };
        let has_more = !reached_start && newest_first.len() > limit;
        newest_first.truncate(limit);
        let next_before = newest_first.last().map(|(cursor, _, _)| cursor.clone());
        let lines = newest_first
            .into_iter()
            .rev()
            .map(|(_, _, entry)| entry)
            .collect();
        Ok(LogPage {
            lines,
            has_more,
            next_before,
        })
    }
}

pub struct LogPage {
    pub lines: Vec<LogEntry>,
    pub has_more: bool,
    pub next_before: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum JournalField {
    Text(String),
    Bytes(Vec<u8>),
}

impl JournalField {
    fn into_text(self) -> String {
        match self {
            Self::Text(text) => text,
            Self::Bytes(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        }
    }
}

#[derive(Deserialize)]
struct JournalLine {
    #[serde(rename = "__CURSOR", default)]
    cursor: String,
    #[serde(rename = "__REALTIME_TIMESTAMP", default)]
    realtime: Option<String>,
    #[serde(rename = "MESSAGE", default)]
    message: Option<JournalField>,
    #[serde(rename = "SYSLOG_IDENTIFIER", default)]
    syslog_identifier: Option<JournalField>,
    #[serde(rename = "_SYSTEMD_UNIT", default)]
    systemd_unit: Option<JournalField>,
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

fn parse_journal_line(line: &str) -> Option<(String, i64, LogEntry)> {
    let value: JournalLine = serde_json::from_str(line).ok()?;
    let raw = value
        .message
        .map(JournalField::into_text)
        .unwrap_or_default();
    let message = strip_ansi_csi(&raw);
    let micros = value
        .realtime
        .as_deref()
        .and_then(|micros| micros.parse::<i64>().ok())
        .unwrap_or(0);
    let time = Some(micros)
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
        .syslog_identifier
        .or(value.systemd_unit)
        .map(JournalField::into_text)
        .unwrap_or_default();
    Some((
        value.cursor,
        micros,
        LogEntry {
            time,
            source,
            message,
        },
    ))
}
