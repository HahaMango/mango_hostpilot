## Purpose

定义可通过管理界面编辑的运行时配置及其 API、持久化和页面行为。

## Requirements

### Requirement: 受保护的可编辑运行时配置 API
系统 SHALL 提供受登录会话和 CSRF 保护的配置 API，只读取和更新 `cookie_secure`、`session_ttl_hours`、`nginx_config_path`、`acme_path` 与 `acme_account_email`。API MUST NOT 返回或接受其他配置字段，包括 `password_hash`。缺少 `nginx_config_path` 的旧配置 MUST 使用默认路径 `/etc/nginx/nginx.conf`；缺少 `acme_path` 的旧配置 MUST 使用默认目录 `/root/.acme.sh`；缺少 `acme_account_email` 时 MUST 返回空值。

#### Scenario: 读取允许编辑的配置
- **WHEN** 已登录管理员请求 `GET /api/config`
- **THEN** 响应仅包含当前的 `cookie_secure`、`session_ttl_hours`、`nginx_config_path`、`acme_path` 和 `acme_account_email`

#### Scenario: 未登录读取配置
- **WHEN** 未登录客户端请求 `GET /api/config`
- **THEN** 接口返回 401，且不返回配置

#### Scenario: 更新部分配置
- **WHEN** 已登录管理员提交带有效 CSRF 令牌且只包含一个允许字段的 `PATCH /api/config`
- **THEN** 只更新该字段并返回更新后的各允许字段

#### Scenario: 拒绝其他配置字段
- **WHEN** 更新请求包含 `listen`、Docker 配置或 `password_hash` 等不允许字段
- **THEN** 接口拒绝请求且不修改配置文件或运行时设置

#### Scenario: 拒绝无效会话时长
- **WHEN** 更新请求中的 `session_ttl_hours` 小于 1 或大于 8760
- **THEN** 接口返回中文参数错误且配置保持不变

#### Scenario: 使用旧配置文件默认路径
- **WHEN** HostPilot 配置文件未包含 `nginx_config_path`
- **THEN** API 返回 `/etc/nginx/nginx.conf` 作为当前路径

#### Scenario: 使用旧配置文件默认 acme.sh 目录
- **WHEN** HostPilot 配置文件未包含 `acme_path`
- **THEN** API 返回 `/root/.acme.sh` 作为当前目录（脚本固定为 `<acme_path>/acme.sh`）

#### Scenario: 拒绝无效 Nginx 路径
- **WHEN** 管理员提交空路径或相对路径
- **THEN** 接口返回中文参数错误且磁盘配置和运行时路径保持不变

#### Scenario: 拒绝无效 acme.sh 目录
- **WHEN** 管理员提交空路径、相对路径或含空格的路径作为 `acme_path`（或指向不存在的目录）
- **THEN** 接口返回中文参数错误且磁盘配置和运行时路径保持不变

#### Scenario: 拒绝无效账户邮箱
- **WHEN** 管理员提交非空但格式明显无效的 `acme_account_email`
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

#### Scenario: Nginx 路径持久化并即时生效
- **WHEN** 管理员提交有效的新 `nginx_config_path` 且 HostPilot 配置文件可写
- **THEN** TOML 仅更新该字段，后续 Nginx 文件操作和可用性状态立即采用新路径

#### Scenario: acme.sh 目录持久化并即时生效
- **WHEN** 管理员提交有效的新 `acme_path` 目录且 HostPilot 配置文件可写
- **THEN** TOML 仅更新该字段，后续 acme 认证扫描与可用性状态立即采用新路径

### Requirement: 配置页自动保存可编辑设置
配置页 SHALL 展示 Cookie Secure 开关、会话时长数字输入、Nginx 配置文件路径输入、acme.sh 目录输入和可选账户邮箱输入。现有 Cookie Secure 与会话时长保存行为 MUST 保持不变；新增路径与邮箱输入值变化后失去焦点时 MUST 自动保存，页面 MUST 以中文展示保存中、成功或失败状态。

#### Scenario: 数字配置失焦保存
- **WHEN** 管理员将会话时长改为有效的新值并使输入框失去焦点
- **THEN** 页面提交新值，成功后显示已保存状态

#### Scenario: 数字配置保存失败
- **WHEN** 会话时长自动保存失败
- **THEN** 页面显示中文错误并恢复最近一次成功保存的值

#### Scenario: 切换 Cookie Secure
- **WHEN** 管理员切换 Cookie Secure 开关
- **THEN** 页面立即提交新值并反馈保存结果

#### Scenario: Nginx 配置路径失焦自动保存
- **WHEN** 管理员输入有效绝对路径并使输入框失去焦点
- **THEN** 页面持久化路径，显示成功状态并刷新 Nginx 菜单可用性

#### Scenario: Nginx 路径保存失败
- **WHEN** Nginx 配置路径失焦自动保存失败
- **THEN** 页面显示中文错误并恢复最近一次成功保存的路径

#### Scenario: acme.sh 目录与邮箱失焦自动保存
- **WHEN** 管理员输入有效 acme.sh 目录（绝对路径）或留空/有效邮箱并使输入框失去焦点
- **THEN** 页面持久化对应设置，显示成功状态并刷新 ACME 菜单可用性

#### Scenario: acme.sh 配置保存失败
- **WHEN** acme.sh 目录或邮箱失焦自动保存失败
- **THEN** 页面显示中文错误并恢复最近一次成功保存的值
