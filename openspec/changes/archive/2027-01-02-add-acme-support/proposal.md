## Why

HostPilot 已能管理系统服务、Docker 和 Nginx 配置，但管理员仍需登录主机查看 acme.sh 证书、确认有效期、手动执行 `--install-cert` 并编辑 DNS API 凭据。把这些高频、易出错的证书操作纳入控制台，可以明确展示证书到期状态，并让签发/续期走统一的非交互任务流程。

## What Changes

- 增加顶层“ACME 证书”菜单与证书管理页；探测 acme.sh 可用性后控制菜单启用状态。
- 扫描 acme.sh 证书目录，展示证书域名、CA、密钥类型、安装目标、创建/续期时间、真实到期时间及剩余天数；不读取或返回私钥内容。
- 支持通过页面执行 `acme.sh --install-cert`，预填已有目标路径，并可选择由 HostPilot 写入固定的 Nginx 重载命令供后续自动续期使用；不接受任意 `--reloadcmd`。
- 支持在页面配置常见 DNS API provider 的 key/secret，写入 acme.sh 的 `account.conf`，接口永不回显完整凭据，供 acme.sh 自身 cron 自动续期使用。
- 支持通过页面发起 DNS-01 签发和手动续期：以后台一次性任务执行 acme.sh 非交互命令，返回任务 ID，前端轮询状态和有限日志，支持取消与刷新恢复；不新增常驻调度器，自动续期仍由 acme.sh cron 负责。
- 在 HostPilot 运行时配置中增加 `acme_path`（acme.sh 所在目录）和可选的 `acme_account_email`，旧配置缺少字段时使用默认值。

## Capabilities

### New Capabilities

- `acme-cert-management`: 扫描并展示 acme.sh 证书与有效期，以及通过参数数组执行单证书 `install-cert`。
- `acme-dns-credentials`: DNS API provider 目录与凭据的只写配置，安全持久化到 acme.sh 的 `account.conf`。
- `acme-cert-issuance`: DNS-01 签发与手动续期的后台任务、状态/日志查询、取消和并发/超时约束。

### Modified Capabilities

- `runtime-config-settings`: 允许读取和持久化更新 acme.sh 目录路径及可选账户邮箱。
- `host-overview`: 系统信息增加 acme.sh 可用性，供导航菜单禁用状态使用。

## Impact

- 后端：配置模型与原子持久化、运行时状态、系统信息、新增 ACME API 与 acme.sh 调用/解析模块、有界任务表。
- 前端：导航增加 ACME 菜单；新增证书列表、签发/安装对话框、DNS 凭据配置页；HostPilot“配置”页增加 acme.sh 目录与邮箱设置。
- 系统操作：以参数数组调用 acme.sh，不经 shell；仅显式安装时可写入受控 Nginx 重载命令；凭据文件保持 0600 且原子写入。
- 依赖：不引入新的重型依赖；证书有效期解析优先使用轻量实现。
