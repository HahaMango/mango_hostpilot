## Context

全新仓库，无既有实现。目标是一台 Linux 主机上的日常运维控制台：受认证的 Web 页面，通过 `systemctl` / `journalctl` 与 Docker daemon 执行操作。部署环境为 systemd 管理的服务器，进程以 root 运行，外部访问经 nginx/Caddy 终止 TLS 并反代到 `127.0.0.1:8080`。

关键约束：

- 单二进制交付，运行时不依赖 Node、数据库或外部中间件。
- 只有一名管理员，不做多租户与角色体系。
- 无审计持久化需求，无需引入数据库。
- 前端需中文界面，表格与操作反馈以 Element Plus 组件为主。

## Goals / Non-Goals

**Goals:**

- 一个可 `cargo build --release` 产出、可直接交给 systemd 运行的服务。
- 覆盖 systemd 单元与 Docker 容器/镜像/网络/卷的查看与常用操作。
- 日志与拉取进度以 SSE 实时推送，且断连后服务端不留残余进程。
- 认证、CSRF、登录限速三件套足以支持在公网反代后安全暴露。

**Non-Goals:**

- Web 终端、容器 exec、文件浏览。
- 主机指标图表与历史数据落库。
- 多主机纳管、容器创建向导、Compose 编排。
- 细粒度 RBAC 与操作审计报表。

## Decisions

### 1. 单 crate + 内嵌前端，而非前后端分离部署

`rust-embed` 把 `web/dist` 编进二进制，`serve` 同时提供 `/api/*` 与 SPA fallback（未命中静态文件时返回 `index.html`）。生产只分发一个文件；开发期 `vite dev` 通过 proxy 指向 `127.0.0.1:8080`。

替代方案：nginx 直接托管前端 + 独立 API 服务——多一个部署单元与 CORS 配置，收益仅是前端可独立更新，本期不需要。

### 2. systemd 走 `systemctl` 子进程，而非 zbus / D-Bus

`tokio::process::Command` 以参数数组方式调用，不经过 shell，杜绝注入。理由：

- `systemctl` 的输出格式已稳定，`journalctl -o json` 直接给出结构化行。
- 部署时的用户习惯（手动验证同一命令）与日志可对照，排障成本低。
- systemd 版本差异由客户端命令自身处理（`--now`、`--output=json` 等）。

替代方案：`zbus` 直连 `org.freedesktop.systemd1`，无子进程开销但需手写大量属性映射，且 `journal` 读取仍需 fanotify/文件解析，复杂度不成比例。

注意事项：

- `list-units --output=json` 需要 systemd ≥ 253，实现中先探测（`systemctl --version` 解析主版本），低于 253 用 `--plain --no-legend` 解析。
- 单元名经正则白名单校验（`^[A-Za-z0-9:_.@\\-]+$`）后才拼进参数。
- `journalctl -f -o json` 的每一行是独立 JSON，按 `MESSAGE`、`__REALTIME_TIMESTAMP`、`_SYSTEMD_UNIT` 映射成前端行模型；`-f` 进程需设置 `kill_on_drop(true)`。

### 3. Docker 走 bollard（HTTP over unix socket）

`Docker::connect_with_unix(socket, 120, API_DEFAULT_VERSION)`，共享一个 `Arc<Docker>`。容器操作、日志 follow、镜像拉取进度都用 bollard 的 stream。

替代方案：调用 `docker` CLI——需要额外解析文本输出且容器日志跟随的自然取消语义更差。

### 4. 实时通道用 SSE，而非 WebSocket

三个流都是单向推送，`EventSource` 自带重连，前端无需引入 ws 封装，axum 侧用 `Sse<impl Stream<Item = Result<Event, Infallible>>>` 即可，省掉 `tokio-tungstenite` 依赖。

代价与处理：

- EventSource 无法带自定义头，故拉取镜像改为 `GET /api/docker/images/pull/stream?image=...`；跨站防护依赖 `SameSite=Strict` Cookie（本次唯一带副作用的 GET，需在代码注释中标注）。
- Nginx 必须 `proxy_buffering off`，并由应用发送 `X-Accel-Buffering: no`。
- 每条流每 15s 发一次 `: ping` 注释，既保活也让写失败尽早暴露从而触发清理。
- 服务端不做断点续传；重连时按 `lines=100` 重新补发，前端自行接受少量重复。

### 5. 会话存内存 + 随机不透明令牌，而非 JWT

`HashMap<token, Session { username, csrf, expires_at }>`，`Mutex` 包裹，登录时生成 32 字节随机 token 与独立 CSRF 令牌。重启即全员登出，符合单管理员场景，也避免了签名密钥轮换问题。

替代方案：JWT——无状态但需要密钥管理与吊销名单，本场景收益为零；SQLite 会话——多一份依赖，重启保持登录的价值不足。

### 6. 单进程 root 运行

systemd 服务以 root 启动，同时拥有 `systemctl` 权限与 Docker socket 权限。简单、无 sudo/polkit 配置成本。

替代方案：非特权 Web 进程 + 特权 sidecar——本期明确不做；在设计中记录该攻击面，通过“默认只听 127.0.0.1 + 反代 TLS + 单账号 + 登录限速”降低风险。

### 7. 错误映射统一

后端定义 `AppError`，映射为稳定状态码与 `{ code, message, detail? }`：参数非法 400、未认证 401、CSRF 失败 403、不存在 404、状态冲突 409、上游失败（systemctl/docker）502/503。前端只按 `code` 做提示分支，`detail` 展示原始 stderr / Docker message。

### 8. 前端结构

`web/` 使用 Vue 3 + TS + Vite + Element Plus + Pinia + Vue Router；axios 实例统一注入 `X-CSRF-Token`，401 时跳登录；日志页封装 `composables/useEventStream.ts` 管理 EventSource 生命周期。

### 9. 开发与构建环境：Windows 源码 + WSL 作为 Linux 构建/验证环境

Windows 无 systemd 与 docker.sock，无法验证本服务的主要行为。开发期源码保留在 Windows 工作区（`D:\work\mango_hostpilot`），WSL Ubuntu 22.04（`systemd=true`，glibc 2.35）通过 `/mnt/d` 挂载同一份源码，承担 `cargo fmt/clippy/build --release` 与运行验证；前端 `npm run build` 仍在 Windows 执行，`web/dist` 由 WSL 侧 `rust-embed` 读取。

- `CARGO_TARGET_DIR=$HOME/.cache/hostpilot-target`，避免 9p 跨盘写 target。
- 目标为 `x86_64-unknown-linux-gnu`，与部署机同一 libc 家族；不做交叉编译。
- Docker 验证要求 Docker Desktop 已启动并开启 WSL 集成，socket 只在 Desktop 运行时存在。
- Windows 侧 `cargo build` 仅作编辑期类型检查；systemd/journalctl/Docker 分支必须在 WSL 内验证。
- npm 代理需指向可达端口（当前 127.0.0.1:7897 在 Windows 侧未监听），否则 `npm ci` 挂起。

## Risks / Trade-offs

- [root 进程被攻破等于主机失守] → 默认绑定回环、强制口令长度、登录限速、CSP 与 `X-Content-Type-Options`/`X-Frame-Options` 响应头；文档中明确“不要直接暴露在公网 HTTP”。
- [SSE 连接数受反代与浏览器限制] → 仅在详情页建立单条流，离开页面即关闭；心跳保证空闲连接不被中间层切断。
- [journalctl 子进程泄漏] → `kill_on_drop(true)` + 写失败即结束流 + 应用退出时由 systemd `KillMode=control-group` 兜底。
- [systemd 版本差异导致解析失败] → 先探测版本并保留回退解析，解析失败时返回 502 并提示升级 systemd。
- [Element Plus 体积较大] → 生产构建按需引入组件（`unplugin-vue-components`），并开启 gzip/br（`tower-http` compression）。
- [操作误触删容器/删卷] → 破坏性操作前端二次确认，后端要求显式 `force` 参数才执行强制路径。
- [无审计] → 本期接受；后续若要补，只需在 `AppError` 旁增加写入 hook，不影响接口形状。

## Migration Plan

仓库为全新项目，无数据迁移。上线步骤：

1. `npm --prefix web ci && npm --prefix web run build && cargo build --release`。
2. `hostpilot hash-password` 生成散列，写入 `/etc/hostpilot/config.toml`。
3. 安装二进制到 `/usr/local/bin/hostpilot`，复制 `deploy/hostpilot.service` 到 `/etc/systemd/system/`，`systemctl daemon-reload && systemctl enable --now hostpilot`。
4. nginx 增加 server 块（关闭 buffering、长 `proxy_read_timeout`），签发证书后从公网访问。
5. 回滚：`systemctl disable --now hostpilot` 并删除 unit 文件；服务无状态数据需要清理。

## Open Questions

- 是否需要“一键诊断”（`systemctl status` + 最近失败单元聚合）作为概览页入口？当前先由概览页汇总接口覆盖。
- 容器日志是否需要支持 `since` / 时间范围筛选？spec 只规定了 `lines`，若实现成本低可顺带加入。
- 是否内置 TLS（rustls）作为无可选反代时的兜底？当前按“仅回环 + 反代”落地。
