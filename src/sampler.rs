use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, RwLock};

const SAMPLE_INTERVAL: Duration = Duration::from_secs(5);
const IDLE_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone)]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub state: String,
    pub cpu_percent: f64,
    pub rss_kb: u64,
}

pub struct Sampler {
    started: Instant,
    last_demand_ms: AtomicU64,
    wake: Notify,
    cpu_percent: RwLock<f64>,
    processes: RwLock<Option<Arc<Vec<ProcessRow>>>>,
}

impl Sampler {
    pub fn start() -> Arc<Self> {
        let sampler = Arc::new(Self {
            started: Instant::now(),
            last_demand_ms: AtomicU64::new(0),
            wake: Notify::new(),
            cpu_percent: RwLock::new(0.0),
            processes: RwLock::new(None),
        });
        tokio::spawn(run_cpu(sampler.clone()));
        tokio::spawn(run_processes(sampler.clone()));
        sampler
    }

    pub async fn cpu_percent(&self) -> f64 {
        *self.cpu_percent.read().await
    }

    /// 进程快照；`None` 表示采样尚未就绪（刚启动或刚被唤醒，尚无差分数据）。
    pub async fn processes(&self) -> Option<Arc<Vec<ProcessRow>>> {
        self.processes.read().await.clone()
    }

    /// 有客户端请求进程数据时调用：刷新最近需求时间，并唤醒采样任务。
    pub fn demand_processes(&self) {
        let now = self.started.elapsed().as_millis() as u64;
        self.last_demand_ms.store(now, Ordering::Relaxed);
        self.wake.notify_one();
    }

    fn idle_for(&self) -> Duration {
        let now = self.started.elapsed().as_millis() as u64;
        let last = self.last_demand_ms.load(Ordering::Relaxed);
        Duration::from_millis(now.saturating_sub(last))
    }
}

struct ProcSample {
    name: String,
    state: String,
    ticks: u64,
    rss_kb: u64,
}

/// 系统总 CPU 常驻采样：只读一次 /proc/stat，开销可以忽略。
async fn run_cpu(sampler: Arc<Sampler>) {
    let mut prev = read_cpu_times();
    loop {
        tokio::time::sleep(SAMPLE_INTERVAL).await;
        let total = read_cpu_times();
        let cpu = match (prev, total) {
            (Some((t0, i0)), Some((t1, i1))) if t1 > t0 => {
                (1.0 - (i1 - i0) as f64 / (t1 - t0) as f64) * 100.0
            }
            _ => 0.0,
        };
        *sampler.cpu_percent.write().await = cpu;
        prev = total;
    }
}

/// 进程级采样：平时阻塞等待；有需求时建立基线，之后每个周期扫描一次，空闲超时后停止并释放内存。
async fn run_processes(sampler: Arc<Sampler>) {
    loop {
        sampler.wake.notified().await;
        if sampler.idle_for() > IDLE_TIMEOUT {
            continue;
        }
        let mut prev_total = read_cpu_times();
        let mut prev_procs = read_processes().await;
        loop {
            tokio::time::sleep(SAMPLE_INTERVAL).await;
            if sampler.idle_for() > IDLE_TIMEOUT {
                break;
            }
            let total = read_cpu_times();
            let procs = read_processes().await;

            let total_delta = match (prev_total, total) {
                (Some((t0, _)), Some((t1, _))) if t1 > t0 => t1 - t0,
                _ => 0,
            };
            let rows: Vec<ProcessRow> = procs
                .iter()
                .map(|(pid, proc)| {
                    let cpu_percent = match prev_procs.get(pid) {
                        Some(prev) if total_delta > 0 && proc.ticks >= prev.ticks => {
                            (proc.ticks - prev.ticks) as f64 / total_delta as f64 * 100.0
                        }
                        _ => 0.0,
                    };
                    ProcessRow {
                        pid: *pid,
                        name: proc.name.clone(),
                        state: proc.state.clone(),
                        cpu_percent,
                        rss_kb: proc.rss_kb,
                    }
                })
                .collect();

            *sampler.processes.write().await = Some(Arc::new(rows));
            prev_total = total;
            prev_procs = procs;
        }
        *sampler.processes.write().await = None;
    }
}

const CMDLINE_MAX_BYTES: u64 = 512;

/// 按需读取进程完整命令行（NUL 分隔转空格），最多读取 `CMDLINE_MAX_BYTES` 字节；内核线程为空串。
pub fn read_cmdline(pid: u32) -> String {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(format!("/proc/{pid}/cmdline")) else {
        return String::new();
    };
    let mut buf = Vec::new();
    if file.take(CMDLINE_MAX_BYTES).read_to_end(&mut buf).is_err() {
        return String::new();
    }
    buf.iter_mut().filter(|b| **b == 0).for_each(|b| *b = b' ');
    String::from_utf8_lossy(&buf).trim_end().to_string()
}

pub fn read_cpu_times() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let fields: Vec<u64> = text
        .lines()
        .next()?
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    if fields.len() < 5 {
        return None;
    }
    let total: u64 = fields.iter().take(8).sum();
    let idle = fields[3] + fields[4];
    Some((total, idle))
}

async fn read_processes() -> HashMap<u32, ProcSample> {
    tokio::task::spawn_blocking(read_processes_blocking)
        .await
        .unwrap_or_default()
}

fn read_processes_blocking() -> HashMap<u32, ProcSample> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Default::default();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            read_process(pid).map(|sample| (pid, sample))
        })
        .collect()
}

fn read_process(pid: u32) -> Option<ProcSample> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?.to_string();
    let fields: Vec<&str> = stat.get(close + 1..)?.split_whitespace().collect();
    let state = fields.first()?.to_string();
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;

    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let rss_kb = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0);

    Some(ProcSample {
        name,
        state,
        ticks,
        rss_kb,
    })
}
