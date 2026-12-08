# HostPilot

Linux 主机运维控制台：单二进制 Web 服务，把 systemd 与 Docker 的日常操作收敛到受认证的中文界面。

- Rust 后端（axum + bollard），前端（Vue 3 + Element Plus）在构建时内嵌进二进制。
- 单管理员登录、内存会话、CSRF 校验、登录限速。
- systemd 单元查询/启停/自启开关/日志（历史 + SSE 实时）。
- Docker 容器、镜像（含拉取进度）、网络、卷的查询与操作。
- 无数据库、无外部中间件，运行时只依赖 Linux + systemd + Docker。

## 构建

开发期源码在 Windows，构建与运行验证在 WSL（Ubuntu 22.04，systemd 已启用）。

```bash
# 前端（Windows 或 WSL 均可，需 Node 20+）
cd web
npm install
npm run build

# 后端（WSL 内执行；target 放到 WSL 原生盘避免跨盘写）
cd /mnt/d/work/mango_hostpilot
cargo build --release --target-dir ~/.cache/hostpilot-target
```

产物：`~/.cache/hostpilot-target/release/hostpilot`（Linux ELF，已包含 `web/dist`）。

## 配置

```bash
sudo mkdir -p /etc/hostpilot
sudo ./hostpilot hash-password          # 交互输入两次口令，输出 $argon2id$...
sudo cp deploy/config.example.toml /etc/hostpilot/config.toml
sudoedit /etc/hostpilot/config.toml     # 填入 password_hash
```

启动时若 `password_hash` 不是合法 Argon2 散列，进程会直接退出。

Docker 状态由启动探测 + 后台定时探测（`docker_probe_interval_secs`、`docker_probe_timeout_ms`）维护并缓存；daemon 不可用时 Docker 相关接口立即返回 503，恢复后自动可用，无需重启进程。单次 Docker 请求超时由 `docker_request_timeout_secs` 控制。

## 安装与运行

```bash
sudo install -m 0755 hostpilot /usr/local/bin/hostpilot
sudo cp deploy/hostpilot.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now hostpilot
systemctl status hostpilot
curl http://127.0.0.1:8080/healthz   # ok
```

服务默认只监听 `127.0.0.1:8080`，请勿直接暴露到公网 HTTP。

## 反向代理

```bash
sudo cp deploy/nginx.conf.example /etc/nginx/sites-available/hostpilot
# 修改 server_name 与证书路径后启用
sudo ln -s /etc/nginx/sites-available/hostpilot /etc/nginx/sites-enabled/
sudo nginx -t && sudo systemctl reload nginx
```

`proxy_buffering off` 与较长的 `proxy_read_timeout` 是日志实时流（SSE）正常工作的前提。

## 开发

```bash
# 后端（WSL）
cargo run --target-dir ~/.cache/hostpilot-target -- serve --config ./config.dev.toml

# 前端热更新（Windows）
cd web && npm run dev   # http://localhost:5173，/api 代理到 127.0.0.1:8080
```

本地开发用的 `config.dev.toml` 可直接复制 `deploy/config.example.toml`，把 `password_hash` 换成
`hostpilot hash-password` 的输出。

## 校验

```bash
cargo fmt --check
cargo clippy --all-targets
cargo build --release
```

## 安全说明

- 进程以 root 运行，才能调用 `systemctl`、读取 `/var/run/docker.sock`；被攻破即主机失守。
- 建议：只监听回环、由反代终止 TLS、使用强口令、保持单管理员模型。
- 会话保存在内存，重启后需重新登录；不做操作审计与多用户。
