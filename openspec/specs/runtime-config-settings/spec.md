## Purpose

定义可通过管理界面编辑的运行时配置及其 API、持久化和页面行为。

## Requirements

### Requirement: 受保护的可编辑运行时配置 API
系统 SHALL 提供受登录会话和 CSRF 保护的配置 API，只读取和更新 `cookie_secure` 与 `session_ttl_hours`。API MUST NOT 返回或接受其他配置字段，包括 `password_hash`。

#### Scenario: 读取允许编辑的配置
- **WHEN** 已登录管理员请求 `GET /api/config`
- **THEN** 响应仅包含当前的 `cookie_secure` 和 `session_ttl_hours`

#### Scenario: 未登录读取配置
- **WHEN** 未登录客户端请求 `GET /api/config`
- **THEN** 接口返回 401，且不返回配置

#### Scenario: 更新部分配置
- **WHEN** 已登录管理员提交带有效 CSRF 令牌且只包含一个允许字段的 `PATCH /api/config`
- **THEN** 只更新该字段并返回更新后的两个允许字段

#### Scenario: 拒绝其他配置字段
- **WHEN** 更新请求包含 `listen`、Docker 配置或 `password_hash` 等不允许字段
- **THEN** 接口拒绝请求且不修改配置文件或运行时设置

#### Scenario: 拒绝无效会话时长
- **WHEN** 更新请求中的 `session_ttl_hours` 小于 1 或大于 8760
- **THEN** 接口返回中文参数错误且配置保持不变

### Requirement: 配置持久化与运行时生效
系统 SHALL 在配置更新成功后原子写回启动时使用的 TOML 文件，保留其他字段和注释，并立即更新对应运行时设置。写入失败时，磁盘配置和运行时设置 MUST 保持原值。

#### Scenario: 持久化并应用设置
- **WHEN** 管理员提交有效的可编辑配置且配置文件可写
- **THEN** TOML 文件仅更新提交的字段，保留其他内容，且后续操作采用新设置

#### Scenario: 配置文件写入失败
- **WHEN** 配置文件无法原子写入
- **THEN** 接口返回中文错误，运行时设置保持原值

#### Scenario: Cookie 安全标记更新
- **WHEN** 管理员更新 `cookie_secure`
- **THEN** 之后签发或清除的会话 Cookie 使用最新标记

#### Scenario: 会话时长更新
- **WHEN** 管理员更新 `session_ttl_hours`
- **THEN** 之后创建的会话使用新时长，已创建会话的过期时间不变

### Requirement: 配置页自动保存可编辑设置
配置页 SHALL 展示 Cookie Secure 开关和会话时长数字输入。数字值变化后失去焦点时 MUST 自动保存；开关变化时 MUST 自动保存。页面 MUST 以中文展示保存中、成功或失败状态。

#### Scenario: 数字配置失焦保存
- **WHEN** 管理员将会话时长改为有效的新值并使输入框失去焦点
- **THEN** 页面提交新值，成功后显示已保存状态

#### Scenario: 数字配置保存失败
- **WHEN** 会话时长自动保存失败
- **THEN** 页面显示中文错误并恢复最近一次成功保存的值

#### Scenario: 切换 Cookie Secure
- **WHEN** 管理员切换 Cookie Secure 开关
- **THEN** 页面立即提交新值并反馈保存结果
