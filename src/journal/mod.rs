use crate::errors::AppError;
use crate::systemd::Systemd;
use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

pub const DEFAULT_LOG_LIMIT: usize = 200;
pub const MAX_LOG_LIMIT: usize = 500;
const MAX_KEYWORD_CHARS: usize = 200;

#[derive(Debug, Deserialize)]
pub struct LogsQuery {
    pub date: Option<String>,
    pub before: Option<String>,
    pub limit: Option<usize>,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub time: String,
    pub source: String,
    pub message: String,
}

#[derive(Serialize)]
pub struct LogPage {
    pub lines: Vec<LogEntry>,
    pub has_more: bool,
    pub next_before: Option<String>,
    pub count: usize,
}

pub enum Source {
    Unit(String),
    Container(String),
}

impl Source {
    fn filter(&self) -> Result<Vec<String>, AppError> {
        match self {
            Self::Unit(name) => {
                Systemd::validate_unit(name)?;
                Ok(vec!["-u".into(), name.clone()])
            }
            Self::Container(id) => {
                let valid = (12..=64).contains(&id.len())
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
                if !valid {
                    return Err(AppError::bad_request("容器 ID 格式非法"));
                }
                let field = if id.len() == 64 {
                    "CONTAINER_ID_FULL"
                } else {
                    "CONTAINER_ID"
                };
                Ok(vec![format!("{field}={id}")])
            }
        }
    }
}

fn day_range(date: Option<&str>) -> Result<(DateTime<Local>, DateTime<Local>), AppError> {
    let day = match date {
        Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map_err(|_| AppError::bad_request("日期格式应为 YYYY-MM-DD"))?,
        None => Local::now().date_naive(),
    };
    let next = day
        .succ_opt()
        .ok_or_else(|| AppError::bad_request("日期超出范围"))?;
    Ok((local_midnight(day)?, local_midnight(next)?))
}

fn local_midnight(day: NaiveDate) -> Result<DateTime<Local>, AppError> {
    day.and_hms_opt(0, 0, 0)
        .and_then(|naive| naive.and_local_timezone(Local).earliest())
        .ok_or_else(|| AppError::bad_request("日期超出范围"))
}

fn log_limit(value: Option<usize>) -> Result<usize, AppError> {
    match value {
        None => Ok(DEFAULT_LOG_LIMIT),
        Some(n) if (1..=MAX_LOG_LIMIT).contains(&n) => Ok(n),
        Some(_) => Err(AppError::bad_request(format!(
            "limit 需在 1 到 {MAX_LOG_LIMIT} 之间"
        ))),
    }
}

fn log_before(value: Option<String>) -> Result<Option<String>, AppError> {
    match value.map(|text| text.trim().to_string()) {
        Some(text) if text.is_empty() => Ok(None),
        Some(text) if text.len() > 1024 => Err(AppError::bad_request("before 参数过长")),
        other => Ok(other),
    }
}

fn log_keyword(value: Option<String>) -> Result<Option<String>, AppError> {
    match value.map(|text| text.trim().to_string()) {
        Some(text) if text.is_empty() => Ok(None),
        Some(text) if text.chars().count() > MAX_KEYWORD_CHARS => Err(AppError::bad_request(
            format!("关键词不能超过 {MAX_KEYWORD_CHARS} 个字符"),
        )),
        other => Ok(other),
    }
}

fn escape_pattern(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        if "\\^$.|?*+()[]{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// 按 journalctl 倒序读取一页；`before` 为上一页最早一行的 `__CURSOR`，为空时返回当天最后 `limit` 行。
pub async fn history(source: Source, query: LogsQuery) -> Result<LogPage, AppError> {
    let filter = source.filter()?;
    let (since, until) = day_range(query.date.as_deref())?;
    let limit = log_limit(query.limit)?;
    let before = log_before(query.before)?;
    let keyword = log_keyword(query.keyword)?;

    let mut args = filter;
    args.extend([
        "-o".into(),
        "json".into(),
        "-r".into(),
        "-n".into(),
        (limit + 2).to_string(),
        "--no-pager".into(),
    ]);
    match &before {
        Some(cursor) => args.push(format!("--cursor={cursor}")),
        None => {
            args.push("--since".into());
            args.push(format!("@{}", since.timestamp()));
            args.push("--until".into());
            args.push(format!("@{}", until.timestamp()));
        }
    }
    if let Some(keyword) = &keyword {
        args.push("-g".into());
        args.push(escape_pattern(keyword));
        args.push("--case-sensitive=false".into());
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
    let mut newest_first: Vec<(String, LogEntry)> = Vec::with_capacity(limit + 2);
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
    if before
        .as_deref()
        .is_some_and(|cursor| newest_first.first().is_some_and(|(c, _)| c == cursor))
    {
        newest_first.remove(0);
    }
    let has_more = newest_first.len() > limit;
    newest_first.truncate(limit);
    let next_before = newest_first.last().map(|(cursor, _)| cursor.clone());
    let lines: Vec<LogEntry> = newest_first
        .into_iter()
        .rev()
        .map(|(_, entry)| entry)
        .collect();
    Ok(LogPage {
        count: lines.len(),
        lines,
        has_more,
        next_before,
    })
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

fn parse_journal_line(line: &str) -> Option<(String, LogEntry)> {
    let value: JournalLine = serde_json::from_str(line).ok()?;
    let raw = value
        .message
        .map(JournalField::into_text)
        .unwrap_or_default();
    let message = strip_ansi_csi(&raw);
    let time = value
        .realtime
        .as_deref()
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
        .syslog_identifier
        .or(value.systemd_unit)
        .map(JournalField::into_text)
        .unwrap_or_default();
    Some((
        value.cursor,
        LogEntry {
            time,
            source,
            message,
        },
    ))
}
