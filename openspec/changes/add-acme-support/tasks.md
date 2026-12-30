## 1. 配置与状态基础

- [ ] 1.1 在 `src/config.rs` 增加 `acme_path`（默认 `/root/.acme.sh`，acme.sh 所在目录）和可选 `acme_account_email`，支持旧配置缺省、绝对目录校验（拒绝含空格的路径）、邮箱校验与原子持久化。
- [ ] 1.2 在 `src/api/config.rs` 的 `GET/PATCH /api/config` 中暴露并更新新字段，保持其他字段不可读写。
- [ ] 1.3 在 `src/state.rs` 保存 acme.sh 运行时路径、acme 操作互斥锁与有界任务表，并更新 `deploy/config.example.toml`。
- [ ] 1.4 在 `/api/system/info` 增加 `acme.available` 探测（`<acme_path>/acme.sh` 可执行且目录含 `account.conf`、`dnsapi/`）。

## 2. acme.sh 封装与证书扫描

- [ ] 2.1 新建 acme 模块，实现参数数组调用封装：`--home`、stdin null、超时、`kill_on_drop`、stdout/stderr 并发逐行读取、ANSI 清理和有限输出。
- [ ] 2.2 实现证书目录扫描：解析 `<domain>.conf` 的 `Le_*` 字段，区分 `_ecc`，损坏项跳过，限制数量并支持分页/搜索，绝不读取 `.key`。
- [ ] 2.3 实现 PEM/base64 + ASN.1 时间解析，从 `fullchain.cer` 第一段提取真实到期时间并用 `chrono` 计算剩余天数与状态。

## 3. 证书 API 与 install-cert

- [ ] 3.1 实现 `GET /api/acme/certs` 与 `GET /api/acme/certs/{name}`。
- [ ] 3.2 实现 `POST /api/acme/certs/{name}/install`：校验标识与绝对路径、拒绝 acme home 内部路径、复用互斥锁并返回有限输出。
- [ ] 3.3 实现可选“续期后自动重载 Nginx”：后端生成并写入固定白名单 reload 命令，提供安装后立即重载 Nginx 的安全调用；不接受自由文本 reloadcmd。
- [ ] 3.4 注册 ACME 路由到 `src/api/mod.rs`，确保受认证与 CSRF 中间件保护。

## 4. DNS API 凭据

- [ ] 4.1 定义精简 provider 目录（ali/dp/tencent/cf/huaweicloud/aws 等），包含 id、中文名、字段与对应环境变量名。
- [ ] 4.2 实现 `account.conf` 读写：shell 单引号安全转义、拒绝换行/控制字符、保留其他行、同目录原子替换并保持 0600。
- [ ] 4.3 实现 `GET /api/acme/dns/providers`（只返回配置状态/脱敏提示）与 `PUT /api/acme/dns/providers/{id}`（写入/清空凭据）。

## 5. 异步签发与续期任务

- [ ] 5.1 实现有界任务表与日志环形缓冲（行数、单行长度上限），插入/查询时懒清理终态任务，空闲时无常驻任务。
- [ ] 5.2 实现 `POST /api/acme/issue`：校验域名/provider/凭据/密钥类型/staging，返回 202 `task_id`，后台非交互执行 DNS-01 签发并在冲突时返回 409。
- [ ] 5.3 实现续期提交接口，使用 `--renew -d <domain> [--ecc]`，强制重签需显式确认。
- [ ] 5.4 实现 `GET /api/acme/tasks/{id}`（支持增量游标）、`POST /api/acme/tasks/{id}/cancel`、进行中任务查询及整体超时和取消逻辑。

## 6. 前端界面

- [ ] 6.1 在路由与布局增加顶层“ACME 证书”菜单，按 `system/info.acme.available` 启用/禁用。
- [ ] 6.2 实现证书列表页：展示域名/SAN、CA、密钥类型、到期时间与剩余天数状态、安装目标，提供安装与续期操作。
- [ ] 6.3 实现签发对话框与任务轮询：域名/provider/密钥类型/staging/可选安装，有限日志展示、取消、刷新恢复和中文状态提示。
- [ ] 6.4 实现安装对话框：四路径预填、“续期后自动重载 Nginx”勾选与结果反馈。
- [ ] 6.5 实现 DNS 凭据配置界面：provider 选择、脱敏状态、填写/清空与中文错误提示。
- [ ] 6.6 在 HostPilot“配置”页增加 acme.sh 目录和可选账户邮箱失焦自动保存，并刷新菜单可用性。

## 7. 校验与收尾

- [ ] 7.1 运行前端构建 `npm --prefix web run build`，再执行 `cargo fmt --check`、`cargo clippy --all-targets`、`cargo build --release`。
- [ ] 7.2 使用测试 acme.sh 目录手工验证证书扫描、install-cert、凭据转义、签发任务轮询/取消与错误反馈。
- [ ] 7.3 确认文档与示例配置说明 acme.sh 自动续期依赖其 cron，HostPilot 不托管续期调度。
