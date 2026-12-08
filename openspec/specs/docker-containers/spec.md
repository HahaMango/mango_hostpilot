# docker-containers Specification

## Purpose
列出与查看 Docker 容器，执行生命周期操作与删除，并在启动时及后台周期探测 daemon 可用性。

## Requirements

### Requirement: 容器列表
系统 SHALL 列出 Docker 容器，支持包含已停止容器与按名称过滤。

#### Scenario: 仅运行中
- **WHEN** 请求 `GET /api/docker/containers`（未传 `all`）
- **THEN** 仅返回运行中容器

#### Scenario: 包含已停止
- **WHEN** 请求带 `all=true`
- **THEN** 返回全部容器，每项包含 `id`、`names`、`image`、`state`、`status`、`ports`、`created`

### Requirement: 容器详情
系统 SHALL 返回容器 inspect 结果供详情页使用。

#### Scenario: 查询容器
- **WHEN** 请求 `GET /api/docker/containers/{id}`
- **THEN** 返回 200，包含镜像、命令、状态、启动时间、重启次数、环境变量、端口映射与挂载点

#### Scenario: 容器不存在
- **WHEN** 请求不存在的容器 ID
- **THEN** 返回 404

### Requirement: 容器生命周期操作
系统 SHALL 支持 `start`、`stop`、`restart`、`pause`、`unpause`。

#### Scenario: 操作成功
- **WHEN** POST `/api/docker/containers/{id}/restart`
- **THEN** 返回 204，前端随后可查询到容器已重新运行

#### Scenario: 状态冲突
- **WHEN** 对已停止容器执行 `pause`
- **THEN** 返回 409，响应体包含 Docker 返回的错误信息

#### Scenario: daemon 不可达
- **WHEN** Docker socket 无法连接
- **THEN** 返回 503，响应体说明 daemon 不可用，且不等待请求超时

### Requirement: Docker 可用性探测
系统 SHALL 在启动时探测 Docker daemon，之后按配置间隔在后台用 `/_ping` 重新探测，并缓存 `available`、`version` 与错误原因。

#### Scenario: daemon 卡死
- **WHEN** Docker socket 可连接但在探测超时内无响应
- **THEN** 视为不可用，`GET /api/system/info` 直接返回缓存的 `available: false` 与错误原因，Docker 路由立即返回 503

#### Scenario: daemon 恢复
- **WHEN** 后台探测在 daemon 恢复后成功
- **THEN** 无需重启进程，Docker 路由恢复可用，`/api/system/info` 返回版本号

#### Scenario: 启动时 daemon 不可用
- **WHEN** 启动时 Docker 不可用
- **THEN** 进程仍正常启动，systemd 与静态资源功能不受影响

### Requirement: 容器删除
系统 SHALL 支持删除容器，可选强制删除与同时删除匿名卷。

#### Scenario: 删除运行中容器
- **WHEN** DELETE `/api/docker/containers/{id}` 且未传 `force`
- **THEN** 返回 409；传 `force=true` 时先停止再删除并返回 204
