## ADDED Requirements

### Requirement: 服务单元列表
系统 SHALL 列出 systemd 单元，支持按类型、活动状态与关键字过滤。

#### Scenario: 默认列表
- **WHEN** 已认证客户端请求 `GET /api/systemd/units`
- **THEN** 返回已加载单元数组，每项包含 `name`、`load`、`active`、`sub`、`description`、`unit_file_state`

#### Scenario: 关键字过滤
- **WHEN** 请求带 `q=nginx`
- **THEN** 仅返回名称或描述匹配 `nginx` 的单元，匹配不区分大小写

#### Scenario: systemd 版本低于 253
- **WHEN** `systemctl list-units` 不支持 `--output=json`
- **THEN** 系统回退到解析 `--plain --no-legend` 输出，返回结构相同的 JSON

### Requirement: 服务单元详情
系统 SHALL 通过 `systemctl show` 返回单元关键属性。

#### Scenario: 查询存在的单元
- **WHEN** 请求 `GET /api/systemd/units/nginx.service`
- **THEN** 返回 200，包含 `active_state`、`sub_state`、`unit_file_state`、`main_pid`、`exec_main_start_timestamp`、`memory_current`、`tasks_current`、`fragment_path`

#### Scenario: 单元不存在
- **WHEN** 请求不存在的单元名
- **THEN** 返回 404，响应体说明该单元未找到

### Requirement: 单元生命周期操作
系统 SHALL 支持对单元执行 `start`、`stop`、`restart`、`reload`。

#### Scenario: 操作成功
- **WHEN** POST `/api/systemd/units/nginx.service/restart`
- **THEN** 返回 200 与操作后的单元状态

#### Scenario: 操作失败
- **WHEN** systemctl 以非零状态退出（如权限不足、单元无 Reload）
- **THEN** 返回 502，响应体包含退出码与 systemctl 标准错误摘要

#### Scenario: 单元名非法
- **WHEN** 单元名包含空白、`/` 或其他 shell 元字符
- **THEN** 返回 400，且不执行任何命令

### Requirement: 开机自启开关
系统 SHALL 支持 `enable` 与 `disable`，可选 `--now` 同时启动或停止。

#### Scenario: 开启自启
- **WHEN** POST `/api/systemd/units/nginx.service/enable` 且 `now=true`
- **THEN** 执行 `systemctl enable --now nginx.service` 并返回最新 `unit_file_state`
