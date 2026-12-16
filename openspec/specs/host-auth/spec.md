# host-auth Specification

## Purpose
提供单管理员身份认证、会话保护、CSRF 防护与登录限速，并附带离线生成 bcrypt 口令散列的命令行工具。

## Requirements

### Requirement: 默认配置文件路径与自动创建
系统 SHALL 在未通过 `--config` 指定路径时，使用当前工作目录下的 `config.toml` 作为配置文件路径。`serve` 与 `hash-password` 在配置文件不存在时 SHALL 自动创建最小配置（包含 `listen`、`username` 与空的 `password_hash`），新建文件权限 MUST 为 `0600`。目录不可写时 MUST 返回中文错误并提示可用 `--config` 指定路径。

#### Scenario: 首次运行自动生成配置
- **WHEN** 当前工作目录不存在 `config.toml` 且用户运行 `hostpilot serve`
- **THEN** 在当前工作目录生成 `config.toml`，权限为 `0600`，其中包含默认 `listen`、`username` 与空 `password_hash`

#### Scenario: 显式指定配置路径
- **WHEN** 用户运行 `hostpilot serve --config /tmp/custom.toml` 且该文件不存在
- **THEN** 在 `/tmp/custom.toml` 生成最小配置，不在当前工作目录创建 `config.toml`

#### Scenario: 二进制目录不可写
- **WHEN** 当前工作目录不可写且用户未指定 `--config`
- **THEN** 命令以非 0 状态退出，错误信息说明目录不可写并提示使用 `--config`

### Requirement: 启动时未设置口令提示
`serve` 启动时若配置文件中的 `password_hash` 缺失、为空或为示例占位符 `$2b$12$REPLACE_ME`，系统 SHALL 在控制台打印包含实际配置文件路径与对应 `hash-password` 命令的中文提示，并以非 0 状态退出。

#### Scenario: 未设置口令启动
- **WHEN** `config.toml` 中 `password_hash` 为空且用户运行 `hostpilot serve`
- **THEN** 进程以非 0 状态退出，标准错误输出包含 `hostpilot`、实际配置路径与 `hash-password` 的完整操作命令

#### Scenario: password_hash 字段缺失
- **WHEN** `config.toml` 中不存在 `password_hash` 字段且用户运行 `hostpilot serve`
- **THEN** 按未设置口令处理，打印操作提示并退出，而不是报告 TOML 解析失败

### Requirement: 管理员口令登录
系统 SHALL 提供单管理员账号登录，凭据取自配置文件的用户名与 bcrypt 口令散列。登录成功时下发会话 Cookie，并返回 CSRF 令牌。

#### Scenario: 凭据正确
- **WHEN** 客户端 POST `/api/login` 提交正确用户名与口令
- **THEN** 返回 200，`Set-Cookie` 携带 `HttpOnly`、`SameSite=Strict`、`Path=/` 的会话令牌，响应体包含当前用户名与 CSRF 令牌

#### Scenario: 凭据错误
- **WHEN** 客户端提交不存在的用户名或错误口令
- **THEN** 返回 401，错误信息统一为“用户名或口令错误”，不暴露哪一项有误

#### Scenario: 配置文件包含明文口令
- **WHEN** 配置项 `password_hash` 非空且不是合法的 bcrypt 散列（示例占位符除外）
- **THEN** 进程拒绝启动，并在标准错误输出中指出该项非法

#### Scenario: 配置文件未设置口令
- **WHEN** 配置项 `password_hash` 缺失、为空或为示例占位符 `$2b$12$REPLACE_ME`
- **THEN** 进程拒绝启动，并按“启动时未设置口令提示”输出操作说明

### Requirement: 会话保护
除登录与健康检查外，所有 `/api/*` 接口 SHALL 要求有效会话；登出后会话立即失效。

#### Scenario: 未携带会话访问
- **WHEN** 未登录客户端请求 `/api/systemd/units`
- **THEN** 返回 401，不返回任何主机数据

#### Scenario: 会话过期
- **WHEN** 会话超过 `session_ttl_hours` 后再次请求受保护接口
- **THEN** 返回 401，且该会话从内存中移除

#### Scenario: 主动登出
- **WHEN** 已登录客户端 POST `/api/logout`，随后用同一 Cookie 请求受保护接口
- **THEN** 登出请求返回 204，后续请求返回 401

### Requirement: CSRF 防护
所有非 GET/HEAD 的 `/api/*` 请求 SHALL 校验 `X-CSRF-Token` 与当前会话绑定的令牌一致。

#### Scenario: 缺少或错误令牌
- **WHEN** 已登录客户端 POST `/api/docker/containers/{id}/stop` 但未携带 `X-CSRF-Token` 或令牌不匹配
- **THEN** 返回 403，且不执行任何 Docker 操作

### Requirement: 登录限速
系统 SHALL 按来源 IP 统计登录失败次数，窗口内达到阈值时拒绝继续尝试。

#### Scenario: 连续失败触发锁定
- **WHEN** 同一 IP 在 60 秒内连续 5 次登录失败
- **THEN** 该 IP 后续登录请求返回 429 并带 `Retry-After`，锁定持续 60 秒

#### Scenario: 成功后清零
- **WHEN** 计数窗口内出现一次成功登录
- **THEN** 该 IP 的失败计数归零

### Requirement: 口令散列生成
系统 SHALL 提供 `hostpilot hash-password` 子命令，从标准输入或交互式提示读取口令，将生成的 bcrypt 散列直接写入目标配置文件并替换 `password_hash` 项，同时保留文件中其他配置项与注释。写入 MUST 采用同目录临时文件加原子替换。

#### Scenario: 生成并写回散列
- **WHEN** 运行 `hostpilot hash-password` 并输入两次一致的口令
- **THEN** 目标配置文件的 `password_hash` 被替换为合法 bcrypt 散列，其他字段与注释保持不变，命令行提示已写入的配置文件路径且不输出明文口令

#### Scenario: 配置文件不存在
- **WHEN** 目标配置文件不存在时运行 `hostpilot hash-password` 并输入合法口令
- **THEN** 自动创建最小配置并写入该口令的 bcrypt 散列

#### Scenario: 口令不合法
- **WHEN** 输入口令少于 8 个字符或两次输入不一致
- **THEN** 命令以非 0 状态退出，配置文件内容保持不变

### Requirement: 管理员在线修改口令
系统 SHALL 在已登录控制台提供配置页面，允许管理员输入新口令和确认口令以修改管理员口令。修改请求 MUST 要求有效登录会话并通过 CSRF 校验。新口令 MUST 至少包含 8 个字符。服务端 MUST 将新口令以 bcrypt 散列形式写入启动时使用的配置文件，保留其他配置项及注释；写入 MUST 使用同目录临时文件和原子替换。口令不得写入日志。写入失败时 MUST 保留原有内存及磁盘口令。修改成功后 MUST 立即撤销所有现有会话并清除当前会话 Cookie。

#### Scenario: 配置页修改口令成功
- **WHEN** 已登录管理员通过配置页提交长度不少于 8 个字符的新口令及一致的确认口令
- **THEN** 配置文件中的 `password_hash` 被替换为新口令的 bcrypt 散列，其他配置项及注释保留，所有现有会话失效，响应清除当前会话 Cookie，页面提示重新登录

#### Scenario: 新口令不符合要求或确认不一致
- **WHEN** 管理员输入少于 8 个字符的新口令，或两次新口令不一致
- **THEN** 页面阻止提交并显示中文校验提示，口令和会话保持不变

#### Scenario: 配置文件写入失败
- **WHEN** 已登录管理员提交符合要求的新口令，但服务端无法原子写入配置文件
- **THEN** 接口返回中文错误，内存和磁盘继续使用原口令，现有会话保持有效

#### Scenario: 密码修改后旧会话失效
- **WHEN** 管理员使用修改前的其他会话 Cookie 请求受保护接口
- **THEN** 接口返回 401，且不能使用旧会话访问主机数据
