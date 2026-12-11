# watchlist Specification

## Purpose
TBD - created by syncing change add-watchlist. Update Purpose after archive.

## Requirements
### Requirement: 用户可关注 systemd 服务和容器
系统 SHALL 允许已登录用户对 systemd 服务和 Docker 容器添加或取消关注。关注状态 MUST 全局共享，并持久化到配置文件所在目录下的 `watchlist.json`。每条记录 MUST 包含 `kind`、`key`、`name`、`description` 和 `added_at`，且 `(kind, key)` MUST 唯一。

#### Scenario: 添加服务关注
- **WHEN** 用户对未关注的服务 `nginx.service` 点击星标
- **THEN** 系统 SHALL 写入一条 `kind` 为 `systemd`、`key` 为 `nginx.service`、`name` 为 `nginx` 的记录，并返回 200

#### Scenario: 添加容器关注
- **WHEN** 用户对未关注的容器 `my-app` 点击星标
- **THEN** 系统 SHALL 写入一条 `kind` 为 `docker`、`key` 为 `my-app` 的记录，`description` 取其镜像名

#### Scenario: 重复关注幂等
- **WHEN** 用户对已关注的项再次添加关注
- **THEN** 系统 SHALL 返回 200，且不新增重复记录

#### Scenario: 取消关注
- **WHEN** 用户对已关注的项取消关注
- **THEN** 系统 SHALL 删除对应记录并返回 204

#### Scenario: 取消不存在的关注
- **WHEN** 用户对未关注的项发起取消关注
- **THEN** 系统 SHALL 返回 204，且不报错

#### Scenario: 非法类型被拒绝
- **WHEN** 请求的 `kind` 不是 `systemd` 或 `docker`
- **THEN** 系统 SHALL 返回 400

#### Scenario: 非法单元名被拒绝
- **WHEN** 添加 systemd 关注时 `key` 未通过单元名校验
- **THEN** 系统 SHALL 返回 400，且不写入文件

### Requirement: 关注数据持久化与容错
系统 SHALL 在每次变更后将关注数据完整写入 `watchlist.json`，写入 MUST 先写临时文件再原子替换。文件不存在时 SHALL 视为空列表。文件内容无法解析时 SHALL 以空列表启动、记录中文警告，且 MUST NOT 覆盖原文件，直到下一次用户变更。

#### Scenario: 重启后保留关注
- **WHEN** 用户添加关注后重启进程
- **THEN** 关注列表 SHALL 与重启前一致

#### Scenario: 文件不存在
- **WHEN** 启动时 `watchlist.json` 不存在
- **THEN** 系统 SHALL 以空关注列表启动，且不报错

#### Scenario: 文件格式错误
- **WHEN** 启动时 `watchlist.json` 无法解析
- **THEN** 系统 SHALL 以空关注列表启动，记录警告，并保留原文件内容不变

#### Scenario: 配置目录不可写
- **WHEN** 启动时配置文件所在目录不可写
- **THEN** 系统 SHALL 启动失败，并输出中文错误提示

### Requirement: 关注列表查询附带实时状态
系统 SHALL 提供 `GET /api/watch`，返回全部关注项，并为每项实时查询状态：systemd 项 MUST 使用与服务详情相同的数据来源，容器项 MUST 使用与容器详情相同的数据来源。容器项 MUST 包含容器 `id`。查询不到的项 SHALL 标记为 `missing: true`，并保留在列表中。

#### Scenario: 返回实时状态
- **WHEN** 用户请求关注列表
- **THEN** 每个 systemd 项 SHALL 包含当前 `active` 与 `sub` 状态，每个容器项 SHALL 包含当前 `state` 与 `id`

#### Scenario: 关注的容器已被删除
- **WHEN** 关注的容器 `my-app` 已不存在
- **THEN** 该项 SHALL 返回 `missing: true`，且仍保留在关注记录中

#### Scenario: Docker 不可用
- **WHEN** Docker daemon 不可用时请求关注列表
- **THEN** 系统 SHALL 仍返回 systemd 项，容器项 SHALL 标记为无法获取状态，不整体失败

### Requirement: 服务页与容器页提供关注按钮
服务页和容器页 SHALL 在每行显示星标按钮，表示该项是否已关注，点击即可切换。列表内容与过滤条件 MUST NOT 因此改变。

#### Scenario: 切换关注
- **WHEN** 用户在服务页点击某行的星标
- **THEN** 该行星标状态 SHALL 立即切换，且列表行数与顺序保持不变

#### Scenario: 关注失败
- **WHEN** 关注接口返回错误
- **THEN** 星标状态 SHALL 恢复为切换前的状态，并显示错误提示

### Requirement: 关注页汇总展示
系统 SHALL 提供 `/watchlist` 页面，在一张表格中同时展示已关注的 systemd 服务和容器，包含类型、名称、描述、状态和操作列。点击名称 SHALL 跳转到现有的服务详情页或容器详情页。用户 SHALL 可在该页取消关注。

#### Scenario: 查看关注列表
- **WHEN** 用户打开 `/watchlist`
- **THEN** 页面 SHALL 展示所有关注项，并区分服务与容器类型

#### Scenario: 跳转详情
- **WHEN** 用户点击关注页中某服务的名称
- **THEN** 系统 SHALL 跳转到 `/services/:name`，展示现有服务详情

#### Scenario: 跳转容器详情
- **WHEN** 用户点击关注页中某容器的名称
- **THEN** 系统 SHALL 跳转到 `/containers/:id`，展示现有容器详情

#### Scenario: 空列表
- **WHEN** 没有任何关注项
- **THEN** 页面 SHALL 显示"暂无关注"提示，并说明可在服务页或容器页添加关注
