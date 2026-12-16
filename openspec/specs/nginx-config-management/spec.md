# nginx-config-management Specification

## Purpose

定义通过 HostPilot 管理当前配置的单个 Nginx 主配置文件的 API、显式 reload 操作和 Web 界面行为。

## Requirements

### Requirement: 管理单个 Nginx 主配置文件
系统 SHALL 允许已登录管理员查看并编辑 HostPilot 当前配置的单个 Nginx 主配置文件。文件路径 MUST 只从 HostPilot 运行时配置取得，客户端 MUST NOT 通过请求参数指定其他路径；文件内容和读取结果 MUST 限制在 1 MiB 以内。

#### Scenario: 查看当前配置
- **WHEN** 已登录管理员请求 `GET /api/nginx/config` 且当前路径指向存在的普通文件
- **THEN** 返回当前配置路径及文件文本内容

#### Scenario: 文件不存在
- **WHEN** 已登录管理员请求配置内容且当前路径不存在
- **THEN** 返回中文错误且不创建文件

#### Scenario: 保存配置
- **WHEN** 管理员通过 `PUT /api/nginx/config` 提交不超过 1 MiB 的文本内容，且当前路径指向存在的普通文件
- **THEN** 系统原子保存该文件并返回成功

#### Scenario: 拒绝超限内容
- **WHEN** 配置文件或待保存内容超过 1 MiB
- **THEN** 系统拒绝读取或保存并返回中文错误，原文件保持不变

#### Scenario: 保存期间目标文件不可用
- **WHEN** 保存时当前配置文件已不存在或不是普通文件
- **THEN** 系统返回中文错误且不创建目标文件

### Requirement: 手动 reload Nginx
系统 SHALL 提供受认证和 CSRF 保护的显式 reload 操作，使用当前配置路径执行 `nginx -s reload -c <路径>`，不得通过 shell 拼接命令。编辑保存 MUST NOT 自动触发 reload。

#### Scenario: 管理员手动 reload
- **WHEN** 管理员点击 reload 并请求 `POST /api/nginx/reload`
- **THEN** 系统使用当前配置路径执行 Nginx reload，成功时返回成功状态

#### Scenario: reload 执行失败
- **WHEN** Nginx 命令无法启动或以非零状态退出
- **THEN** 接口返回中文错误及有限长度的执行输出，页面保留已保存的配置内容

#### Scenario: 未登录或 CSRF 校验失败
- **WHEN** 未登录客户端调用 Nginx 管理接口，或非 GET 请求缺少有效 CSRF 令牌
- **THEN** 请求分别被认证或 CSRF 中间件拒绝，且不读取、写入文件或执行命令

### Requirement: Nginx 菜单与单文件配置页面
Web 界面 SHALL 增加 Nginx 主菜单及单一“配置”子页。配置文件不存在时主菜单 MUST 禁用；存在时允许进入配置页。配置页 MUST 提供文本查看、编辑、显式保存和手动 reload 操作，并以中文反馈读取、保存和 reload 结果。

#### Scenario: 配置文件存在时显示菜单
- **WHEN** 系统信息报告当前 Nginx 配置文件存在
- **THEN** Nginx 菜单可用，且子菜单只有“配置”页

#### Scenario: 配置文件不存在时禁用菜单
- **WHEN** 系统信息报告当前 Nginx 配置文件不存在
- **THEN** Nginx 主菜单被禁用

#### Scenario: 修改路径后刷新可用状态
- **WHEN** 管理员在 HostPilot“配置”页成功保存新的 Nginx 配置路径
- **THEN** Web 界面重新读取可用状态并按新路径更新 Nginx 菜单

#### Scenario: 显式保存与 reload
- **WHEN** 管理员修改配置文本并点击保存
- **THEN** 页面只保存文件，不自动 reload；管理员之后可单独点击 reload
