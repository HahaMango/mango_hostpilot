## Why

在 Linux 主机上做日常运维（重启服务、看容器状态、翻日志）目前只能依赖 SSH 加一堆命令，多人协作时无法统一授权、也没有可视的当前状态。需要一个单二进制、无外部运行时依赖的 Web 主机助手，把最常用的 systemd 与 Docker 运维动作收敛到一个受认证的页面里。

## What Changes

- 新增 Rust 服务 `hostpilot`：单二进制，内嵌前端静态资源，`hostpilot serve` 直接对外提供 HTTP 服务。
- 新增配置与口令工具：`/etc/hostpilot/config.toml` + `hostpilot hash-password` 生成 Argon2 口令散列。
- 新增认证：单管理员账号登录、HttpOnly + SameSite=Strict 会话 Cookie、非 GET 请求 CSRF 令牌校验、登录失败按 IP 限速。
- 新增 systemd 管理：服务单元列表与状态、单元详情、start/stop/restart/reload、enable/disable，以及 `journalctl` 日志读取与实时流。
- 新增 Docker 管理：容器列表与 inspect、start/stop/restart/pause/unpause/remove、容器日志读取与实时跟随；镜像列表/拉取（带进度）/删除；网络与卷的列表与删除。
- 新增主机概览：主机名、内核、uptime、systemd 与 Docker 版本、服务异常数与容器状态分布。
- 实时通道使用 SSE（`text/event-stream`），覆盖服务日志、容器日志、镜像拉取进度三类长连接；客户端断开即终止对应子进程或 Docker 流。
- 新增部署产物：`deploy/hostpilot.service`（root 运行）、nginx 反代示例（关闭 buffering）、README 构建说明。

**非目标**（本期不做）：Web 终端 / 容器 exec、主机指标图表、操作审计持久化、多用户与角色、远程多主机纳管、容器编排与创建向导、文件浏览。

## Capabilities

### New Capabilities

- `host-auth`：单管理员口令认证、会话生命周期、CSRF 防护、登录限速。
- `host-overview`：主机与 Docker/systemd 基础信息、异常与状态汇总。
- `systemd-management`：systemd 单元的查询、生命周期操作与开机自启开关。
- `docker-containers`：容器查询、生命周期操作与删除。
- `docker-resources`：镜像、网络、卷的查询与清理，镜像拉取进度。
- `log-streaming`：服务与容器日志的历史读取、实时 SSE 推送、断连清理。

### Modified Capabilities

无（仓库内尚无既有 specs）。

## Impact

- 新增代码：`src/`（axum 路由、认证、systemd 子进程封装、bollard 封装、SSE 管道）、`web/`（Vue 3 + Element Plus + Vite）、`deploy/`。
- 新增依赖：`axum`、`tokio`、`bollard`、`rust-embed`、`argon2`、`tower-http`、`clap`、`toml`、`tracing`。
- 运行环境要求：Linux + systemd；进程需 root 以调用 `systemctl` / 读取 `/var/run/docker.sock`。
- 暴露面：默认仅监听 `127.0.0.1:8080`，由 nginx/Caddy 终止 TLS；SSE 端点要求反代关闭 buffering 与超时。
- 无数据库、无外部中间件；会话保存在进程内存，重启后需重新登录。
