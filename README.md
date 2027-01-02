# HostPilot

Linux 主机运维控制台：单二进制 Web 服务，把 systemd 与 Docker 的日常操作收敛到受认证的中文界面。

- Rust 后端（axum + bollard），前端（Vue 3 + Element Plus）在构建时内嵌进二进制。
- 单管理员登录、内存会话、CSRF 校验、登录限速。
- systemd 单元查询/启停/自启开关/日志（历史 + SSE 实时）。
- Docker 容器、镜像（含拉取进度）、网络、卷的查询与操作。
- acme.sh 证书查看/安装、DNS-01 签发与续期任务、DNS API 凭据配置（可选）。
- 无数据库、无外部中间件，运行时只依赖 Linux + systemd + Docker。

## 构建

开发期源码在 Windows，构建与运行验证在 WSL（Ubuntu 22.04，systemd 已启用）。

```bash
# 前端（Windows 或 WSL 均可，需 Node 20+）
cd web
npm install
npm run build

# 后端（WSL 内执行；target 放到 WSL 原生盘避免跨盘写）
cd /home/mango_hostpilot/mango_hostpilot
cargo build --release --target-dir ~/.cache/hostpilot-target
```

产物：`~/.cache/hostpilot-target/release/hostpilot`（Linux ELF，已包含 `web/dist`）。

## 配置

配置文件默认位于**当前工作目录**的 `config.toml`。`serve` 与 `hash-password` 在文件不存在时会自动生成最小配置（权限 `0600`），首次使用在希望存放配置的目录中运行：

```bash
./hostpilot hash-password   # 交互输入两次口令，bcrypt 散列直接写回 config.toml
./hostpilot serve
```

若未先设置口令就运行 `serve`，进程会打印包含实际配置路径的 `hash-password` 命令提示并以非 0 状态退出。若当前工作目录不可写，使用 `--config` 指定可写路径：

```bash
./hostpilot --config /opt/hostpilot/config.toml hash-password
./hostpilot --config /opt/hostpilot/config.toml serve
```

启动时若 `password_hash` 缺失、为空或为示例占位符 `$2b$12$REPLACE_ME`，按未设置口令处理；其他非法值会直接报错退出。需要自定义监听地址等其他配置时，可参考 `deploy/config.example.toml` 修改同目录的 `config.toml`。

Docker 状态只在请求时实时探测（`/_ping` 与版本查询各 3 秒超时），没有后台轮询；daemon 不可用时 Docker 相关接口返回 503，恢复后自动可用，无需重启进程。单次 Docker 请求超时由 `docker_request_timeout_secs` 控制。

ACME 证书功能通过 `acme_path`（默认 `/root/.acme.sh`，指向 acme home 目录，脚本固定为 `<acme_path>/acme.sh`）定位 acme.sh，可用性要求该目录下存在可执行的 `acme.sh`、`account.conf` 与 `dnsapi/`；可选 `acme_account_email` 用于首次注册 ACME 账户。自动续期仍依赖 acme.sh 自身安装的 cron 任务（root crontab 定时执行 `--cron`），HostPilot 只负责查看、手动安装/签发/续期与写入 `account.conf` 凭据，不托管续期调度；HostPilot 重启会丢失进行中的签发/续期任务，证书磁盘状态为最终事实来源。

## 安装与运行

```bash
sudo install -D -m 0755 hostpilot /opt/hostpilot/hostpilot
sudo cp deploy/mango_hostpilot.service /etc/systemd/system/hostpilot.service
(cd /opt/hostpilot && sudo ./hostpilot hash-password)   # 在 /opt/hostpilot/config.toml 写入口令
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
cargo run --target-dir ~/.cache/hostpilot-target -- --config ./config.dev.toml serve

# 前端热更新（Windows）
cd web && npm run dev   # http://localhost:5173，/api 代理到 127.0.0.1:8080
```

本地开发用的 `config.dev.toml` 可复制 `deploy/config.example.toml`，再运行：

```bash
cargo run --target-dir ~/.cache/hostpilot-target -- --config ./config.dev.toml hash-password
```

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
