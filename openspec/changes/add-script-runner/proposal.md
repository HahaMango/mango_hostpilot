## Why

运维人员需要在控制台上执行服务器上预先准备好的运维脚本，并实时查看输出。同时，目前只有启动和 Docker 状态的少量日志，所有接口的请求没有记录，无法追溯谁在何时执行了什么操作。HostPilot 以 root 运行，因此脚本执行和请求审计都必须可追溯。

## What Changes

- 新增脚本执行能力：只执行 `dir` 配置目录下预先放置的脚本，不接受网页传入任意命令；参数以数组形式传入，不经过 shell；支持超时、取消、实时日志（SSE）和运行记录。
- 脚本文件仅由服务器运维维护，不提供网页上传或编辑。
- 新增请求日志：在 API 路由最外层增加中间件，记录每个 `/api/*` 请求的方法、路径、状态码、耗时、客户端 IP 与登录用户（未登录则记为匿名）。日志通过 `tracing` 输出。
- 脚本运行时额外记录审计日志：用户、脚本名、参数、开始/结束时间、退出码。

## Capabilities

### New Capabilities
- `script-runner`: 列出并运行预置脚本，提供运行记录、实时日志推送、超时与取消。
- `request-logging`: 对所有 API 请求在最外层记录结构化访问日志。

### Modified Capabilities
<!-- 无：现有能力的需求不变 -->

## Impact

- 配置：`config.toml` 新增 `[scripts]` 段（`dir`、`timeout_secs`）。
- 后端：新增 `src/scripts/`、`src/api/scripts.rs`；`src/api/mod.rs` 注册路由并挂载请求日志中间件；`src/state.rs` 保存运行记录。
- 前端：新增脚本页面，复用 `useEventStream.ts` 展示日志。
- 接口：新增 `GET /api/scripts`、`POST /api/scripts/{name}/run`、`GET /api/scripts/runs/{id}/stream`、`POST /api/scripts/runs/{id}/cancel`。
- 安全：沿用现有 Cookie 会话与 CSRF 校验；脚本名需通过白名单正则并确认位于 `dir` 之内。
- 部署：`deploy/config.example.toml` 同步更新；脚本目录需由运维创建并设置权限。
