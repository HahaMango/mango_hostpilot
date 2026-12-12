# AGENTS.md

HostPilot 是单二进制的 Linux 主机运维控制台：Rust（axum + bollard）后端内嵌 Vue 3 + Element Plus 前端。界面文案和错误提示均为中文，新增内容也保持中文。

## 开发准则

- 一切设计以性能优先、内存占用优先：先评估数据量和常驻内存，再考虑实现便利。
- 后端避免不必要的克隆、分配和全量缓冲；日志、journalctl、镜像拉取等大输出必须流式或逐行处理，不整体读入内存。
- 列表、日志、缓存等结构必须有上限或分页；会话、登录限速等内存表需定期清理过期项。
- 优先按需请求和事件驱动，避免常驻后台任务和高频轮询。
- 前端避免把大列表全量渲染到 DOM；SSE 日志限制缓存行数；不引入不必要的依赖。
- 新增依赖前评估其对二进制体积、编译时间和运行时内存的影响。
- 性能或内存相关的取舍，需在 PR 或变更说明中写明。

## 构建与校验

- `web/dist` 由 `rust-embed` 在编译期嵌入（`src/api/mod.rs`）。缺少 `web/dist` 时 `cargo build`/`cargo check` 会在编译期失败。改完前端先执行 `npm --prefix web install`，再执行 `npm --prefix web run build`，之后才能跑 cargo。
- 后端开发：`cargo run -- serve --config ./config.dev.toml`；前端热更新：`npm --prefix web run dev`（5173 端口，`/api`、`/healthz` 代理到 `127.0.0.1:8080`）。
- 仓库校验：`cargo fmt --check`、`cargo clippy --all-targets`、`cargo build --release`。`cargo clippy` 是唯一的静态检查，且未加 `-D warnings`。
- 没有 Rust 单元测试、CI 工作流或前端 lint/typecheck 脚本。端到端验证靠 curl 脚本：`scripts/e2e.sh`（认证、systemd、SSE）和 `scripts/docker-e2e.sh`（Docker 测试数据）。脚本硬编码了 `/home/mango_hostpilot/mango_hostpilot`、`/home/chiva/.cache/hostpilot-target`、18080/18081 端口，且需要 root（Docker 脚本还需要 Docker daemon）；运行前先改这些常量。
- 没有 `rust-toolchain` 文件；edition 2024 与 let-chains 要求 Rust >= 1.88。若本 checkout 中 `cargo` 不在 PATH，用 `RUSTUP_HOME=/home/chiva/.rustup CARGO_HOME=/home/chiva/.cargo PATH=/home/chiva/.cargo/bin:$PATH` 运行。

## 架构

- 入口 `src/main.rs`（`serve`、`hash-password`）。路由与中间件在 `src/api/mod.rs`；认证/会话/CSRF 在 `src/auth/mod.rs`；systemd 与 Docker 封装在 `src/systemd/`、`src/docker/`；SSE 辅助在 `src/api/stream.rs`。
- 会话是内存中的 Cookie（`hostpilot_session`，HttpOnly、SameSite=Strict）。除 `/api/login` 外所有 `/api/*` 都需要该 Cookie；除 `/api/login` 外所有非 GET 的 `/api/*` 还需要登录或 `GET /api/session` 返回的 `X-CSRF-Token`。登录限速为每 IP 60 秒内 5 次失败。
- 日志与镜像拉取使用 SSE；`EventSource` 不能设置请求头，因此 SSE 仅靠 Cookie 认证。`GET /api/docker/images/pull/stream?image=` 是有意为之的带副作用 GET。SSE 响应必须保持不缓冲（`X-Accel-Buffering: no`）。
- systemd 通过 `systemctl`/`journalctl` 子进程加参数数组调用，不经过 shell。新增路径都要用 `Systemd::validate_unit` 校验单元名。systemd >= 253 用 JSON 输出，旧版本回退到 `--plain --no-legend` 解析。
- Docker 仅通过 unix socket 使用 bollard（`pipe` feature），API 版本由 `docker_api_version` 固定（默认 1.45）。daemon 不可用在启动时被容忍（`state.docker = None`，Docker 路由返回 503）——不要改成启动失败。
- 错误统一用 `AppError`，序列化为 `{ code, message, detail? }`。状态码约定：400 参数错误、401 未认证、403 CSRF、404 不存在、409 冲突、502/503 上游失败。axios 拦截器展示 `message`，401 时跳转 `/login`。
- 前端用 unplugin 自动导入，因此 `ElMessage` 等 Element Plus API 无需 import。`web/auto-imports.d.ts`、`web/components.d.ts` 由 Vite 生成（已 gitignore）；`@/` 指向 `web/src`。SSE 事件名（`log`、`progress`、`error`、`end`）在 `web/src/composables/useEventStream.ts` 消费。

## 配置与部署

- 运行时配置默认 `/etc/hostpilot/config.toml`；`password_hash` 必须是合法 Argon2id 散列，否则进程启动即退出。用 `hostpilot hash-password` 生成。本地 `config*.toml` 已 gitignore，从 `deploy/config.example.toml` 复制。
- 进程以 root 运行以调用 `systemctl`、读取 `/var/run/docker.sock`，默认监听 `127.0.0.1:8080`。`deploy/nginx.conf.example` 已为 SSE 关闭代理缓冲并放宽超时，两者都是实时日志正常工作的前提。
- `web/dist`、生成声明文件、`node_modules`、本地配置和密钥均已 gitignore，不要提交。

## OpenSpec

功能变更以 OpenSpec change 形式记录在 `openspec/changes/`（当前为 `add-hostpilot-mvp`，含 proposal、design、specs、tasks）。用 `/opsx-*` 命令进行 propose、apply、sync、archive；项目上下文在 `openspec/config.yaml`。
