# host-auth Specification

## Purpose
提供单管理员身份认证、会话保护、CSRF 防护与登录限速，并附带离线生成 Argon2id 口令散列的命令行工具。

## Requirements

### Requirement: 管理员口令登录
系统 SHALL 提供单管理员账号登录，凭据取自配置文件的用户名与 Argon2id 口令散列。登录成功时下发会话 Cookie，并返回 CSRF 令牌。

#### Scenario: 凭据正确
- **WHEN** 客户端 POST `/api/login` 提交正确用户名与口令
- **THEN** 返回 200，`Set-Cookie` 携带 `HttpOnly`、`SameSite=Strict`、`Path=/` 的会话令牌，响应体包含当前用户名与 CSRF 令牌

#### Scenario: 凭据错误
- **WHEN** 客户端提交不存在的用户名或错误口令
- **THEN** 返回 401，错误信息统一为“用户名或口令错误”，不暴露哪一项有误

#### Scenario: 配置文件包含明文口令
- **WHEN** 配置项 `password_hash` 不是合法的 Argon2id 散列
- **THEN** 进程拒绝启动，并在标准错误输出中指出该项非法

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
系统 SHALL 提供 `hostpilot hash-password` 子命令，从标准输入或交互式提示读取口令并输出可直接写入配置的 Argon2id 散列。

#### Scenario: 生成散列
- **WHEN** 运行 `hostpilot hash-password` 并输入口令
- **THEN** 标准输出仅包含一行 `$argon2id$...` 散列，不输出明文口令
