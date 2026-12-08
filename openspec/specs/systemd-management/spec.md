# systemd-management Specification

## Purpose
浏览 systemd 单元、查看单元详情，执行 start/stop/restart/reload 与开机自启开关，并按单元来源过滤系统自带服务。

## Requirements

### Requirement: 服务单元列表
系统 SHALL 列出 systemd 单元，支持按类型、活动状态与关键字过滤。

#### Scenario: 默认列表
- **WHEN** 已认证客户端请求 `GET /api/systemd/units`
- **THEN** 返回已加载单元数组，每项包含 `name`、`load`、`active`、`sub`、`description`、`unit_file_state`、`fragment_path`、`origin`

#### Scenario: 单元来源标记
- **WHEN** 单元的单元文件路径可读
- **THEN** `origin` 按路径归类：`/etc`、`/usr/local` 及其他非系统目录为 `local`；`/usr/lib/systemd`、`/lib/systemd` 为 `vendor`；`/run` 为 `runtime`；无单元文件（not-found 或 masked）为 `none`
- **AND** snapd 托管的 `snap.*`、`snap-*` 单元即使单元文件位于 `/etc` 也归为 `vendor`

#### Scenario: 读取单元文件路径失败
- **WHEN** 批量 `systemctl show` 执行失败或返回空
- **THEN** 列表仍返回 200，各项 `fragment_path` 为空、`origin` 为 `none`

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

### Requirement: 系统服务过滤
服务页 SHALL 提供“隐藏系统服务”开关，默认开启，开启时仅显示 `origin` 为 `local` 的单元，并展示已隐藏数量与每个单元的来源标签。

#### Scenario: 默认隐藏系统服务
- **WHEN** 用户首次打开服务页
- **THEN** 仅显示 `origin` 为 `local` 的单元，页头显示单元总数与已隐藏数量

#### Scenario: 关闭过滤
- **WHEN** 用户关闭“隐藏系统服务”开关
- **THEN** 显示全部单元，且该选择被记住，下次打开仍保持关闭
