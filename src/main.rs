mod api;
mod auth;
mod config;
mod docker;
mod errors;
mod journal;
mod sampler;
mod state;
mod systemd;
mod watchlist;

use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

// #[global_allocator]
// static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(name = "hostpilot", version, about = "Linux 主机运维控制台")]
struct Cli {
    /// 配置文件路径，默认当前工作目录下的 config.toml
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 启动 Web 服务
    Serve,
    /// 读取口令并将 bcrypt 散列写入配置文件
    HashPassword,
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Command::HashPassword => {
            let result = config::resolve_path(cli.config).and_then(|path| hash_password(&path));
            if let Err(err) = result {
                eprintln!("设置口令失败: {err}");
                std::process::exit(1);
            }
        }
        Command::Serve => {
            let path = match config::resolve_path(cli.config) {
                Ok(path) => path,
                Err(err) => {
                    eprintln!("启动失败: {err}");
                    std::process::exit(1);
                }
            };
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("无法创建 Tokio 运行时");
            if let Err(err) = runtime.block_on(serve(path)) {
                eprintln!("启动失败: {err}");
                std::process::exit(1);
            }
        }
    }
}

fn hash_password(path: &Path) -> Result<(), String> {
    use std::io::{IsTerminal, Read};

    let (password, confirm) = if std::io::stdin().is_terminal() {
        let password = rpassword::prompt_password("请输入管理员口令: ")
            .map_err(|e| format!("读取口令失败: {e}"))?;
        let confirm = rpassword::prompt_password("请再次输入口令: ")
            .map_err(|e| format!("读取口令失败: {e}"))?;
        (password, Some(confirm))
    } else {
        let mut buffer = String::new();
        std::io::stdin()
            .read_to_string(&mut buffer)
            .map_err(|e| format!("读取标准输入失败: {e}"))?;
        (buffer.lines().next().unwrap_or_default().to_string(), None)
    };

    if password.chars().count() < 8 {
        return Err("口令至少 8 个字符".to_string());
    }
    if let Some(confirm) = confirm
        && confirm != password
    {
        return Err("两次输入不一致".to_string());
    }

    let hash =
        bcrypt::hash(password, bcrypt::DEFAULT_COST).map_err(|e| format!("计算散列失败: {e}"))?;
    config::ensure_exists(path)?;
    write_password_hash(path, &hash)?;
    println!("已写入 {}", path.display());
    Ok(())
}

fn write_password_hash(path: &Path, hash: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("无法读取配置文件 {}: {e}", path.display()))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("配置文件解析失败 {}: {e}", path.display()))?;
    doc["password_hash"] = toml_edit::value(hash);
    write_atomic(path, doc.to_string().as_bytes())
}

fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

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

async fn serve(path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    config::ensure_exists(&path)?;
    let config = config::Config::load(&path)?;
    if !config.password_is_set()? {
        return Err("未设置管理员口令，请先运行: hostpilot hash-password"
            .to_string()
            .into());
    }
    let state = Arc::new(state::AppState::new(config, &path).await?);

    let listener = tokio::net::TcpListener::bind(&state.config.listen).await?;
    tracing::info!("hostpilot 正在监听 http://{}", listener.local_addr()?);

    axum::serve(
        listener,
        api::router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("收到退出信号，正在关闭");
}
