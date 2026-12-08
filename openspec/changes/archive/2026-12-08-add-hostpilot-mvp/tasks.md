## 1. 项目骨架

- [x] 1.1 初始化 Cargo 项目，按 design 添加依赖（axum/tokio/bollard/rust-embed/argon2/tower-http/clap/toml/tracing）
- [x] 1.2 建立模块目录：`config`、`auth`、`errors`、`api/{mod,systemd,docker,stream}`、`systemd`、`docker`
- [x] 1.3 实现 `config.rs`：读取 `/etc/hostpilot/config.toml`（可用 `--config` 覆盖），默认值 `listen=127.0.0.1:8080`、`session_ttl_hours=12`
- [x] 1.4 `errors.rs` 定义 `AppError` 与 `{code,message,detail}` 响应，统一状态码映射
- [x] 1.5 clap 子命令 `serve` 与 `hash-password`，`serve` 启动 axum 并输出监听地址日志（tracing）
- [x] 1.6 `rust-embed` 提供静态资源与 SPA fallback，未命中静态文件返回 `index.html`
- [x] 1.7 加安全响应头中间件（CSP、`X-Content-Type-Options`、`X-Frame-Options`）与 gzip/br 压缩
- [x] 1.8 提供 `GET /healthz` 免认证健康检查

## 2. 认证与会话

- [x] 2.1 `hostpilot hash-password` 读取口令并输出 Argon2id 散列（不回显明文）
- [x] 2.2 启动时校验 `password_hash` 合法性，非法则报错退出
- [x] 2.3 内存会话存储：随机 token、独立 CSRF、过期清理任务
- [x] 2.4 `POST /api/login`：校验口令、下发 HttpOnly + SameSite=Strict Cookie、返回用户名与 CSRF
- [x] 2.5 `GET /api/session` 与 `POST /api/logout`（204 并立即失效会话）
- [x] 2.6 认证中间件：除 `/healthz`、`/api/login` 外所有 `/api/*` 要求会话
- [x] 2.7 CSRF 中间件：非 GET/HEAD 校验 `X-CSRF-Token`
- [x] 2.8 登录限速：按 IP 计数 5 次/60s，返回 429 + `Retry-After`，成功后清零

## 3. systemd 能力

- [x] 3.1 单元名白名单校验与 `systemctl` 参数数组调用封装（无 shell）
- [x] 3.2 探测 systemd 主版本，决定使用 `--output=json` 或 `--plain --no-legend` 回退解析
- [x] 3.3 `GET /api/systemd/units`：支持 `type`、`state`、`q` 过滤
- [x] 3.4 `GET /api/systemd/units/{name}`：`systemctl show` 关键属性映射，不存在返回 404
- [x] 3.5 操作接口 `start/stop/restart/reload`，成功后回读状态，失败返回 502 + stderr 摘要
- [x] 3.6 `enable/disable` 支持 `now` 参数
- [x] 3.7 `GET /api/systemd/summary`：失败单元数与总数
- [x] 3.8 `GET /api/systemd/units` 增加 `fragment_path` 与 `origin`（`local`/`vendor`/`runtime`/`none`）：批量 `systemctl show` 读取单元文件路径，失败降级为 `none`；`summary` 跳过该步骤

## 4. Docker 能力

- [x] 4.1 `docker/mod.rs` 建立 `Docker` 连接（unix socket，路径可配置），daemon 不可达统一 503
- [x] 4.2 `GET /api/docker/containers`（`all`、`q`）与 `GET /api/docker/containers/{id}` inspect 映射
- [x] 4.3 容器 `start/stop/restart/pause/unpause`，状态冲突返回 409
- [x] 4.4 `DELETE /api/docker/containers/{id}` 支持 `force`、`volumes`
- [x] 4.5 镜像列表与删除（被引用未 force 返回 409）
- [x] 4.6 网络列表与删除（使用中返回 409）
- [x] 4.7 卷列表与删除（使用中返回 409）
- [x] 4.8 `GET /api/docker/summary`：按状态统计容器数
- [x] 4.9 `GET /api/system/info`：主机、systemd、docker 版本与可达性，单项失败不影响整体
- [x] 4.10 Docker 可用性探测：启动探测 + 后台定时 `/_ping` 探测并缓存状态，`/api/system/info` 与 Docker 路由读缓存快速失败，daemon 恢复自动可用；请求/探测超时可配置

## 5. SSE 实时通道

- [x] 5.1 通用 SSE 工具：`text/event-stream` 响应头、`Cache-Control: no-cache`、`X-Accel-Buffering: no`
- [x] 5.2 15s 注释心跳 `: ping` 与写失败即终止流的包装流
- [x] 5.3 `GET /api/systemd/units/{name}/logs` 与 `/logs/stream`：`journalctl -o json` 解析，`lines` 上限 2000，标记截断
- [x] 5.4 日志流子进程 `kill_on_drop(true)`，客户端断开后无残留
- [x] 5.5 `GET /api/docker/containers/{id}/logs` 与 `/logs/stream`：合并 stdout/stderr，按 `lines` 补发
- [x] 5.6 `GET /api/docker/images/pull/stream?image=`：逐层进度事件，结束发 `event: end`，失败发 `event: error`

## 6. 前端

- [x] 6.1 初始化 `web/`（Vue 3 + TS + Vite + Element Plus + Pinia + Vue Router + 按需引入）
- [x] 6.2 配置 dev proxy 到 `127.0.0.1:8080`，生产 `base` 与资源路径适配 SPA fallback
- [x] 6.3 axios 实例：自动带 `X-CSRF-Token`，401 跳转登录，统一 ElMessage 错误提示
- [x] 6.4 登录页与路由守卫
- [x] 6.5 布局：侧边导航 + 顶栏（主机名、登出），路由 `/`、`/services`、`/services/:name`、`/containers`、`/containers/:id`、`/images`、`/networks`
- [x] 6.6 概览页：主机信息卡片、服务异常数、容器状态统计，3s 轮询
- [x] 6.7 服务页：表格 + 关键字/状态过滤、启停重启操作、自启开关，操作后刷新
- [x] 6.8 服务详情页：属性展示、历史日志、实时日志开关与自动滚动
- [x] 6.9 容器页与详情页：列表/过滤/生命周期操作/删除二次确认、inspect 摘要
- [x] 6.10 `useEventStream.ts`：EventSource 封装、错误提示、离开页面关闭连接
- [x] 6.11 镜像页：列表、删除确认、拉取输入框与进度展示
- [x] 6.12 网络与卷页：列表与删除确认，冲突错误提示
- [x] 6.13 服务页“隐藏系统服务”开关：默认开启、`localStorage` 记忆、来源标签与已隐藏数量，空结果提示

## 7. 交付与文档

- [x] 7.1 `deploy/hostpilot.service`（root、`KillMode=control-group`、`Restart=on-failure`）
- [x] 7.2 `deploy/nginx.conf.example`：反代、`proxy_buffering off`、长 `proxy_read_timeout`
- [x] 7.3 `README.md`：构建命令、`hash-password` 流程、安装与反代配置
- [x] 7.4 本地验证：WSL Ubuntu 内执行 `cargo fmt --check`、`cargo clippy`、`cargo build --release`；Windows 侧 `npm --prefix web run build` 通过
- [x] 7.5 手工验收：登录 → 看服务列表 → 重启一个测试单元 → 打开实时日志 → 容器启停 → 拉取镜像（本机无 Docker daemon：已完成登录、服务列表、单元重启、实时日志、前端加载与 Docker 不可用 503 验收；容器启停与拉取镜像需在有 daemon 的主机复验）
