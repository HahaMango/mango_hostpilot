use crate::acme::exec::{CancelToken, truncate_chars};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const MAX_TASKS: usize = 20;
pub const MAX_LOG_LINES: usize = 200;
pub const MAX_LINE_CHARS: usize = 500;
pub const TASK_RETENTION: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogLine {
    pub seq: u64,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct TaskView {
    pub id: String,
    pub kind: String,
    pub description: String,
    pub status: TaskStatus,
    pub logs: Vec<LogLine>,
    pub cursor: u64,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

struct AcmeTask {
    id: String,
    kind: String,
    description: String,
    status: TaskStatus,
    lines: VecDeque<LogLine>,
    next_seq: u64,
    exit_code: Option<i32>,
    error: Option<String>,
    created_at: String,
    finished_at: Option<String>,
    finished_instant: Option<Instant>,
    cancel: Option<Arc<CancelToken>>,
}

impl AcmeTask {
    fn view(&self, since: u64) -> TaskView {
        TaskView {
            id: self.id.clone(),
            kind: self.kind.clone(),
            description: self.description.clone(),
            status: self.status,
            logs: self
                .lines
                .iter()
                .filter(|line| line.seq >= since)
                .cloned()
                .collect(),
            cursor: self.next_seq,
            exit_code: self.exit_code,
            error: self.error.clone(),
            created_at: self.created_at.clone(),
            finished_at: self.finished_at.clone(),
        }
    }
}

pub struct AcmeTaskStore {
    tasks: VecDeque<AcmeTask>,
}

impl Default for AcmeTaskStore {
    fn default() -> Self {
        Self::new()
    }
}

impl AcmeTaskStore {
    pub fn new() -> Self {
        Self {
            tasks: VecDeque::new(),
        }
    }

    fn cleanup(&mut self, now: Instant) {
        self.tasks.retain(|task| match task.finished_instant {
            Some(finished) => now.duration_since(finished) < TASK_RETENTION,
            None => true,
        });
    }

    pub fn insert(
        &mut self,
        kind: &str,
        description: String,
        cancel: Arc<CancelToken>,
    ) -> Result<String, String> {
        let now = Instant::now();
        self.cleanup(now);
        while self.tasks.len() >= MAX_TASKS {
            let Some(index) = self
                .tasks
                .iter()
                .position(|task| task.status != TaskStatus::Running)
            else {
                break;
            };
            self.tasks.remove(index);
        }
        if self.tasks.len() >= MAX_TASKS {
            return Err("ACME 任务数量已达上限，请稍后再试".to_string());
        }
        let id = random_id()?;
        self.tasks.push_back(AcmeTask {
            id: id.clone(),
            kind: kind.to_string(),
            description,
            status: TaskStatus::Running,
            lines: VecDeque::new(),
            next_seq: 0,
            exit_code: None,
            error: None,
            created_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            finished_at: None,
            finished_instant: None,
            cancel: Some(cancel),
        });
        Ok(id)
    }

    pub fn append_line(&mut self, id: &str, text: &str) {
        let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) else {
            return;
        };
        if task.status != TaskStatus::Running {
            return;
        }
        let text = truncate_chars(text, MAX_LINE_CHARS);
        let seq = task.next_seq;
        task.next_seq += 1;
        task.lines.push_back(LogLine { seq, text });
        while task.lines.len() > MAX_LOG_LINES {
            task.lines.pop_front();
        }
    }

    pub fn finish(
        &mut self,
        id: &str,
        status: TaskStatus,
        exit_code: Option<i32>,
        error: Option<String>,
    ) {
        let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) else {
            return;
        };
        if task.status != TaskStatus::Running {
            return;
        }
        task.status = status;
        task.exit_code = exit_code;
        task.error = error;
        task.finished_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));
        task.finished_instant = Some(Instant::now());
        task.cancel = None;
    }

    pub fn get_view(&mut self, id: &str, since: u64) -> Option<TaskView> {
        self.cleanup(Instant::now());
        self.tasks
            .iter()
            .find(|task| task.id == id)
            .map(|task| task.view(since))
    }

    pub fn running_view(&mut self) -> Option<TaskView> {
        self.cleanup(Instant::now());
        self.tasks
            .iter()
            .find(|task| task.status == TaskStatus::Running)
            .map(|task| task.view(0))
    }

    pub fn cancel(&mut self, id: &str) -> CancelOutcome {
        let now = Instant::now();
        self.cleanup(now);
        let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) else {
            return CancelOutcome::NotFound;
        };
        if task.status != TaskStatus::Running {
            return CancelOutcome::NotRunning;
        }
        if let Some(token) = task.cancel.take() {
            token.cancel();
        }
        task.status = TaskStatus::Cancelled;
        task.finished_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));
        task.finished_instant = Some(now);
        CancelOutcome::Cancelled(task.view(0))
    }

    pub fn tail_lines(&self, id: &str, count: usize) -> Vec<String> {
        let Some(task) = self.tasks.iter().find(|task| task.id == id) else {
            return Vec::new();
        };
        task.lines
            .iter()
            .rev()
            .take(count)
            .map(|line| line.text.clone())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }
}

pub enum CancelOutcome {
    NotFound,
    NotRunning,
    Cancelled(TaskView),
}

fn random_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("无法生成任务标识: {error}"))?;
    let mut out = String::with_capacity(32);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}
