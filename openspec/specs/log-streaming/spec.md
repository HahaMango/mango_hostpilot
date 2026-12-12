# log-streaming Specification

## Purpose
读取 systemd 单元与容器的历史日志，支持按时间范围与关键词筛选、游标翻页。

## Requirements

### Requirement: 历史日志读取
系统 SHALL 支持按行数读取 systemd 单元与容器最近日志，并可通过 `since` / `until`（毫秒时间戳）限定时间范围。日志时间戳 SHALL 以毫秒时间戳（UTC 为基准的 epoch 毫秒，`number`）返回，由前端按浏览器本地时区展示。日志消息 SHALL 按 UTF-8 解码，且 SHALL 去除 ANSI CSI 转义序列（如 `\x1b[2m`、`\x1b[0m`）。

#### Scenario: 默认读取
- **WHEN** 请求 `GET /api/systemd/units/{name}/logs?since=...&until=...`（未传 `lines`）
- **THEN** 返回该时间范围内最近 200 行，按时间升序排列，每行包含毫秒时间戳、来源与消息

#### Scenario: 缺少时间范围
- **WHEN** 请求未携带 `since` 或 `until`
- **THEN** 返回 400，提示 `since 与 until 不能为空`

#### Scenario: 按时间范围翻页
- **WHEN** 请求携带 `since`、`until` 与 `before` 游标
- **THEN** 返回的日志仍限定在 `[since, until)` 范围内，不会跨出所选日期

#### Scenario: 超过上限
- **WHEN** 请求 `lines=100000`
- **THEN** 系统将本次读取截断到 2000 行并在响应中标记已截断

#### Scenario: 容器日志
- **WHEN** 请求 `GET /api/docker/containers/{id}/logs?lines=200`
- **THEN** 返回该容器标准输出与标准错误合并后的最近 200 行

#### Scenario: 中文日志
- **WHEN** journald 以字节数组形式返回包含 UTF-8 中文的 `MESSAGE`
- **THEN** 系统按 UTF-8 解码得到正确的中文文本，不产生逐字节拆分的乱码；无法解码的字节以替换字符表示

#### Scenario: 含颜色控制码的日志
- **WHEN** 日志消息包含 ANSI 颜色控制序列（例如 `systemctl status` 的输出）
- **THEN** 返回的消息不包含这些控制序列，仅保留可见文本
