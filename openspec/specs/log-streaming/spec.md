# log-streaming Specification

## Purpose
读取 systemd 单元与容器的历史日志，并通过 SSE 实时推送新增日志，包含补发、保活与断开清理。

## Requirements

### Requirement: 历史日志读取
系统 SHALL 支持按行数读取 systemd 单元与容器最近日志。

#### Scenario: 默认读取
- **WHEN** 请求 `GET /api/systemd/units/{name}/logs`（未传 `lines`）
- **THEN** 返回最近 200 行，按时间升序排列，每行包含时间戳、来源与消息

#### Scenario: 超过上限
- **WHEN** 请求 `lines=100000`
- **THEN** 系统将本次读取截断到 2000 行并在响应中标记已截断

#### Scenario: 容器日志
- **WHEN** 请求 `GET /api/docker/containers/{id}/logs?lines=200`
- **THEN** 返回该容器标准输出与标准错误合并后的最近 200 行

### Requirement: SSE 实时推送
系统 SHALL 通过 `text/event-stream` 推送服务与容器的新增日志。

#### Scenario: 建立实时流
- **WHEN** 已认证客户端打开 `GET /api/systemd/units/{name}/logs/stream`
- **THEN** 响应头包含 `Content-Type: text/event-stream`、`Cache-Control: no-cache` 与 `X-Accel-Buffering: no`，先补发最近 100 行，随后持续推送 `event: log`

#### Scenario: 保活
- **WHEN** 流处于空闲状态
- **THEN** 每 15 秒发送一次 SSE 注释心跳 `: ping`，保持连接与反代会话不被中断

#### Scenario: 客户端断开
- **WHEN** 浏览器关闭 EventSource 或网络中断
- **THEN** 服务端在下一次写入失败时终止对应 `journalctl` 子进程或丢弃 Docker 日志流，不残留进程

#### Scenario: 数据源错误
- **WHEN** 日志来源不可读（权限不足或单元/容器已不存在）
- **THEN** 推送 `event: error` 携带原因，随后关闭连接，客户端不再自动重连该地址
