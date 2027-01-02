use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Notify;

const MAX_LINE_BYTES: usize = 4096;

pub type LineCallback = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            self.notify.notified().await;
        }
    }
}

pub struct RunResult {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub output: String,
}

/// 参数数组调用 acme.sh，不经过 shell；stdin 置空，stdout/stderr 并发逐行读取。
pub async fn run(
    script: &Path,
    home: &Path,
    args: &[String],
    timeout: Duration,
    cancel: Option<&CancelToken>,
    on_line: Option<LineCallback>,
    capture_limit: Option<usize>,
) -> Result<RunResult, String> {
    let mut command = Command::new(script);
    command
        .arg("--home")
        .arg(home)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);

    let mut child = command
        .spawn()
        .map_err(|error| format!("无法启动 acme.sh: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 acme.sh 标准输出".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法读取 acme.sh 错误输出".to_string())?;

    let capture =
        capture_limit.map(|limit| Arc::new(std::sync::Mutex::new((String::new(), limit))));
    let make_callback =
        |user: Option<LineCallback>, capture: Option<Arc<std::sync::Mutex<(String, usize)>>>| {
            let callback: LineCallback = Arc::new(move |line: &str| {
                if let Some(capture) = &capture
                    && let Ok(mut guard) = capture.lock()
                {
                    let (buffer, limit) = &mut *guard;
                    if buffer.len() < *limit {
                        let remaining = *limit - buffer.len();
                        if line.len() <= remaining {
                            buffer.push_str(line);
                        } else {
                            let mut used = 0;
                            for ch in line.chars() {
                                if used + ch.len_utf8() > remaining {
                                    break;
                                }
                                used += ch.len_utf8();
                                buffer.push(ch);
                            }
                        }
                        buffer.push('\n');
                    }
                }
                if let Some(user) = &user {
                    user(line);
                }
            });
            callback
        };
    let out_callback = make_callback(on_line.clone(), capture.clone());
    let err_callback = make_callback(on_line, capture.clone());

    let mut readers = vec![
        tokio::spawn(read_lines(stdout, out_callback)),
        tokio::spawn(read_lines(stderr, err_callback)),
    ];

    let mut timed_out = false;
    let mut cancelled = false;
    let mut status = None;

    {
        let wait = child.wait();
        tokio::pin!(wait);
        let sleep = tokio::time::sleep(timeout);
        tokio::pin!(sleep);
        let cancel_fut = async {
            match cancel {
                Some(token) => token.cancelled().await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::pin!(cancel_fut);
        tokio::select! {
            result = &mut wait => {
                status = Some(result.map_err(|error| format!("等待 acme.sh 退出失败: {error}"))?);
            }
            _ = &mut sleep => {
                timed_out = true;
            }
            _ = &mut cancel_fut => {
                cancelled = true;
            }
        }
    }

    if timed_out || cancelled {
        kill_child(&mut child);
        let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
    }

    for handle in &mut readers {
        if tokio::time::timeout(Duration::from_secs(3), &mut *handle)
            .await
            .is_err()
        {
            handle.abort();
        }
    }

    let output = capture
        .and_then(|capture| capture.lock().ok().map(|guard| guard.0.clone()))
        .unwrap_or_default()
        .trim_end()
        .to_string();
    let exit_code = status.and_then(|status| status.code());
    let success = status.is_some_and(|status| status.success());

    Ok(RunResult {
        success,
        exit_code,
        timed_out,
        cancelled,
        output,
    })
}

fn kill_child(child: &mut tokio::process::Child) {
    if let Some(pid) = child.id() {
        #[cfg(unix)]
        unsafe {
            // 子进程设置了独立进程组，连带结束 acme.sh 启动的 curl 等子进程
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    let _ = child.start_kill();
}

async fn read_lines<R>(mut reader: R, callback: LineCallback)
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut buffer = [0u8; 4096];
    let mut line: Vec<u8> = Vec::with_capacity(256);
    let mut truncated = false;
    loop {
        let count = match reader.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(count) => count,
        };
        for &byte in &buffer[..count] {
            if byte == b'\n' {
                if !line.is_empty() || truncated {
                    let text = String::from_utf8_lossy(&line);
                    let cleaned = strip_ansi(&text);
                    let cleaned = cleaned.trim_end();
                    if !cleaned.is_empty() {
                        callback(cleaned);
                    }
                }
                line.clear();
                truncated = false;
            } else if line.len() < MAX_LINE_BYTES {
                line.push(byte);
            } else {
                truncated = true;
            }
        }
    }
    if !line.is_empty() || truncated {
        let text = String::from_utf8_lossy(&line);
        let cleaned = strip_ansi(&text);
        let cleaned = cleaned.trim_end();
        if !cleaned.is_empty() {
            callback(cleaned);
        }
    }
}

pub fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    while let Some(&next) = chars.peek() {
                        chars.next();
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
            continue;
        }
        if ch == '\r' {
            continue;
        }
        if ch == '\t' {
            output.push(' ');
            continue;
        }
        if ch.is_control() {
            continue;
        }
        output.push(ch);
    }
    output
}

pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
