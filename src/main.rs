mod acme;
mod api;
mod auth;
mod config;
mod docker;
mod errors;
mod journal;
mod nginx;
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
    config::write_password_hash(path, &hash)?;
    println!("已写入 {}", path.display());
    Ok(())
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
