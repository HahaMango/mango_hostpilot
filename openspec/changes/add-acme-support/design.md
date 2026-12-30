## Context

HostPilot 是 root 运行的 Rust（axum + tokio）单二进制控制台，内嵌 Vue 3 前端。现有 Nginx 模块以“服务端配置路径 + 参数数组调用 + 原子写入 + 登录/CSRF 保护”的方式工作；项目约束是性能与内存优先、避免常驻后台任务和全量缓冲大输出。

acme.sh 是一个由 shell 脚本和状态目录组成的客户端（默认 `/root/.acme.sh`），没有 daemon。它通过 root crontab 每天执行 `--cron` 自动续期；证书目录 `<home>/<domain>[_ecc]/` 保存 conf 和 PEM 文件，DNS API 凭据保存在 `<home>/account.conf`，自动续期依赖该文件。HostPilot 需要读取状态、显式安装证书、管理凭据并触发非交互签发/续期。

## Goals / Non-Goals

**Goals:**
- 在页面展示证书元数据、真实到期时间与剩余天数，不暴露私钥内容。
- 通过受控参数执行 `--install-cert`，支持安装后由 HostPilot 安全重载 Nginx，并把固定 reload 命令写入证书 conf 供自动续期复用。
- 管理常见 DNS API provider 凭据，安全写入 `account.conf` 并只写不回显。
- 以一次性后台任务执行 DNS-01 签发与手动续期，前端轮询状态和有限日志，支持取消与刷新恢复。
- 运行时配置可修改 acme.sh 目录和可选账户邮箱；acme.sh 不可用时菜单禁用。

**Non-Goals:**
- 不实现自己的续期调度器；自动续期仍由 acme.sh cron 负责。
- 不管理 acme.sh 安装/升级/cron 配置，不接管 account 注册详情。
- 不支持 Webroot/HTTP-01、多 CA 切换、批量签发、部署后重载任意服务。
- 不开放任意 `--reloadcmd` 输入。
- 任务状态不跨 HostPilot 重启持久化。

## Decisions

1. **配置项与可用性探测。** 增加 `acme_path`（默认 `/root/.acme.sh`，指向 acme home 目录而非具体脚本）和可选 `acme_account_email`。脚本固定取 `<acme_path>/acme.sh`，调用时传 `--home <acme_path>`（不修改 `HOME`）；`acme_path` 含空格时拒绝。`/api/system/info` 的 `acme.available` 要求 `<acme_path>/acme.sh` 存在可执行且 `<acme_path>` 下存在 `account.conf`、`dnsapi/`；只代表可管理，不代表 cron 已安装。沿用运行时配置的旧配置回退与原子写回。

2. **证书扫描而非 `acme.sh --list`。** 直接遍历 `<home>/*/` 目录，读取 `<domain>.conf` 的 `Le_*` 字段并解析 `fullchain.cer` 第一段 PEM 的有效期。到期时间用轻量 PEM/base64 + ASN.1 时间解析（避免逐证书 fork openssl，也不引入重型 X.509 crate），用现有 `chrono` 格式化。`Le_NextRenewTime` 仅作为下次续期时间展示，不代替真实到期时间。扫描数量设上限并支持分页/搜索；损坏条目跳过。`_ecc` 目录作为独立条目，显示密钥类型。绝不读取 `.key` 文件内容。

3. **统一 acme.sh 调用封装。** 所有命令通过参数数组调用，不经 shell；`stdin` 设为 null；`kill_on_drop`；超时控制；stdout/stderr 并发逐行读取，避免管道写满阻塞。短命令（install）限制输出字节数；长任务（issue/renew）保留最近固定行数环形缓冲，超出部分丢弃但继续读取。清除 ANSI 控制序列；错误 `detail` 只保留关键尾部输出。

4. **install-cert 与 reload 白名单。** 请求只接受已扫描证书标识和绝对目标路径；拒绝指向 acme home 内部或非普通文件目标。不接收任意 `--reloadcmd`。对话框的“续期后自动重载 Nginx”勾选由后端生成固定命令（如 `nginx -s reload -c <当前 Nginx 配置路径>`，路径来自运行时配置并转义；或 `systemctl reload nginx`）写入 conf；未勾选时不修改已有 reloadcmd。安装成功后可立即由 HostPilot 调用现有 Nginx reload；若用户未勾选则仅提示。所有 install 与 issue/renew 共用一把异步互斥锁串行化。

5. **凭据写 `account.conf`。** 后端维护精简 provider 目录（id、显示名、字段、对应环境变量名）。写入 `account.conf` 时对每个值做严格 shell 单引号转义并拒绝换行/控制字符，保留其他已有行，同目录临时文件原子替换并保持 0600。读取接口只返回 provider 列表、字段名与 `configured`/脱敏提示，永不返回完整值；更新为 write-only，支持清空。凭据保存在 `account.conf` 的原因：acme.sh 自己的 cron 续期不经过 HostPilot。

6. **异步任务 + 轮询而非 SSE。** `POST /api/acme/issue` 或 renew 返回 202 和随机 `task_id`，在进程内 `tokio::spawn` 一次性任务。任务表有上限（如 20）并在插入/查询时懒清理终态过期项；日志有界（如 200 行、单行截断）。状态为 running/succeeded/failed/cancelled，支持取消（杀掉子进程）和整体超时（如 15 分钟）。前端运行期间轮询任务接口（带 `since` 游标增量取日志），终态即停止，页面隐藏时降低频率；`task_id` 存 `sessionStorage` 以支持刷新恢复，并提供查询进行中任务的接口。空闲时无常驻任务，符合性能约束。

7. **签发参数与流程。** 首版仅 DNS-01：域名列表（校验主机名格式、去重、上限、支持通配符）、已配置的 provider、密钥类型（如 ec-256/2048）、`--staging`。调用前确保账户已注册（使用配置的邮箱或 acme.sh 默认），阻止同一时间多个 acme 任务。签发成功后可引导进入 install 流程；手动续期使用 `--renew -d <domain> [--ecc]`，强制重签需显式确认。

## Risks / Trade-offs

- [root 权限下写 `account.conf` 会被 shell source，转义错误等于命令执行] → 严格单引号转义、拒绝控制字符、原子替换 0600，并对该写路径做重点审查。
- [`--reloadcmd` 由 acme.sh 用 shell 执行] → 不允许自由文本，只由后端生成固定白名单命令；已有 reloadcmd 只读展示。
- [acme.sh cron 与 HostPilot 操作可能并发] → HostPilot 侧全局互斥锁；UI 提示外部 cron 并发风险；不尝试修改 acme.sh 调度。
- [acme.sh 位置不固定] → 运行时可配置路径；不可用时菜单禁用但可在配置页修正。
- [签发耗时长、可能失败或断连] → 异步任务 + 有界日志 + 超时 + 取消；重启后任务丢失，磁盘证书状态为准。
- [Let's Encrypt 限速] → 提供 staging 开关；强制重签二次确认；错误返回关键原始信息。
- [扫描大量证书或 `fullchain.cer` 损坏] → 限制扫描数量、分页、跳过损坏条目；只读取第一段证书解析有效期。
- [HostPilot 进程重启导致运行中任务中止] → 文档与 UI 明确该语义；重试幂等性由 acme.sh 状态决定。
