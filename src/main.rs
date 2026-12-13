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
use std::path::PathBuf;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

// #[global_allocator]
// static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(name = "hostpilot", version, about = "Linux 主机运维控制台")]
struct Cli {
    /// 配置文件路径，默认 /etc/hostpilot/config.toml
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 启动 Web 服务
    Serve,
    /// 读取口令并输出 Argon2id 散列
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
            if let Err(err) = hash_password() {
                eprintln!("生成口令散列失败: {err}");
                std::process::exit(1);
            }
        }
        Command::Serve => {
            let path = cli
                .config
                .unwrap_or_else(|| PathBuf::from(config::DEFAULT_CONFIG_PATH));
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

fn hash_password() -> Result<(), String> {
    use argon2::Argon2;
    use argon2::password_hash::PasswordHasher;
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

    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|e| format!("计算散列失败: {e}"))?;
    println!("{hash}");
    Ok(())
}

async fn serve(path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let config = config::Config::load(&path)?;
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
