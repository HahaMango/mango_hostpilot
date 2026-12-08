# docker-resources Specification

## Purpose
管理 Docker 镜像、网络与卷：列表、拉取（含 SSE 进度）与删除，并正确处理被占用资源的冲突。

## Requirements

### Requirement: 镜像管理
系统 SHALL 列出与删除本地镜像，并支持拉取镜像时展示进度。

#### Scenario: 镜像列表
- **WHEN** 请求 `GET /api/docker/images`
- **THEN** 返回数组，每项包含 `id`、`tags`、`size`、`created`

#### Scenario: 拉取镜像
- **WHEN** 已认证客户端打开 `GET /api/docker/images/pull/stream?image=nginx:latest`
- **THEN** 以 SSE 推送 Docker 返回的逐层进度事件，拉取结束后发送 `event: end` 并关闭连接

#### Scenario: 拉取失败
- **WHEN** 镜像名不存在或仓库不可达
- **THEN** 推送 `event: error` 携带 Docker 错误信息后关闭连接

#### Scenario: 删除镜像
- **WHEN** DELETE `/api/docker/images/{id}`，镜像仍被容器引用且未传 `force`
- **THEN** 返回 409 并说明原因

### Requirement: 网络管理
系统 SHALL 列出与删除 Docker 网络。

#### Scenario: 网络列表
- **WHEN** 请求 `GET /api/docker/networks`
- **THEN** 返回数组，每项包含 `id`、`name`、`driver`、`scope`、`container_count`

#### Scenario: 删除使用中的网络
- **WHEN** DELETE 一个仍有容器连接的预置网络
- **THEN** 返回 409，不删除任何资源

### Requirement: 卷管理
系统 SHALL 列出与删除 Docker 卷。

#### Scenario: 卷列表
- **WHEN** 请求 `GET /api/docker/volumes`
- **THEN** 返回数组，每项包含 `name`、`driver`、`mountpoint`、`created_at`

#### Scenario: 删除使用中的卷
- **WHEN** DELETE 一个被容器挂载的卷
- **THEN** 返回 409 并说明该卷正在使用
