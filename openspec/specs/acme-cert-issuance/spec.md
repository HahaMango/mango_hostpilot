# acme-cert-issuance Specification

## Purpose
通过进程内一次性后台任务执行 acme.sh DNS-01 签发与手动续期，并提供任务状态查询、日志增量读取与取消。

## Requirements

### Requirement: 后台签发任务
系统 SHALL 提供受登录会话和 CSRF 保护的 `POST /api/acme/issue`，接受域名列表、已配置 DNS provider、密钥类型及可选的 staging/安装选项，立即返回 202 与随机 `task_id`，在进程内以后台一次性任务执行非交互 DNS-01 签发命令。系统 MUST NOT 为签发启动常驻调度器；同一时间只允许一个 acme.sh 写操作任务，重复提交 MUST 返回 409。签发参数无效或包含不安全域名时 MUST 拒绝且不启动进程。

#### Scenario: 提交签发任务
- **WHEN** 管理员提交合法域名、已配置 provider 和密钥类型
- **THEN** 接口返回 202 和 `task_id`，后台以参数数组启动 `acme.sh --issue` 非交互执行

#### Scenario: 通配符与多域名
- **WHEN** 管理员提交包含通配符和多个域名的合法列表
- **THEN** 任务以对应 `-d` 参数启动 DNS-01 签发

#### Scenario: 使用 staging
- **WHEN** 管理员勾选 staging 并提交签发
- **THEN** 命令包含 staging 参数且任务日志说明使用测试环境

#### Scenario: 重复提交或并发操作
- **WHEN** 已有 acme 任务正在运行且管理员再次提交签发或续期
- **THEN** 接口返回 409 且不启动第二个 acme.sh 进程

#### Scenario: 未配置 provider 或凭据
- **WHEN** 提交的 provider 不存在或尚未配置凭据
- **THEN** 接口返回中文参数错误且不启动任务

#### Scenario: 停止读取日志后进程不会阻塞
- **WHEN** 签发任务产生大量 stdout/stderr 输出
- **THEN** 后端持续读取并丢弃超出缓冲上限的内容，子进程不会因管道写满而挂起

### Requirement: 任务状态查询与取消
系统 SHALL 提供受登录会话保护的 `GET /api/acme/tasks/{id}` 查询任务状态和日志，以及 `POST /api/acme/tasks/{id}/cancel` 取消任务。任务状态 MUST 为 running、succeeded、failed 或 cancelled 之一；日志 MUST 有固定行数和单行长度上限并支持增量游标读取。任务整体 MUST 有超时限制，终态任务 MUST 在有限时间后被清理且任务表有数量上限。HostPilot 重启后任务表丢失，证书磁盘状态为最终事实来源。

#### Scenario: 轮询运行中任务
- **WHEN** 前端携带 `task_id` 和日志游标请求任务接口
- **THEN** 返回当前状态以及游标之后的有限新增日志行

#### Scenario: 任务成功或失败
- **WHEN** 后台进程退出
- **THEN** 任务状态变为 succeeded 或 failed，失败时附带非零退出状态与关键输出摘要

#### Scenario: 取消任务
- **WHEN** 管理员对运行中任务提交取消
- **THEN** 子进程被终止，任务状态变为 cancelled

#### Scenario: 任务超时
- **WHEN** 任务运行超过后端设定时限
- **THEN** 子进程被终止，任务状态变为 failed 并说明超时

#### Scenario: 终态清理
- **WHEN** 任务进入终态超过保留时间或任务表达到上限
- **THEN** 旧终态任务被清理，新的签发任务仍可提交

### Requirement: 手动续期任务
系统 SHALL 提供受登录会话和 CSRF 保护的续期提交接口，对已扫描证书以 `--renew` 执行手动续期任务，并复用任务状态、日志、取消、并发与超时语义。强制重签 MUST 需要显式确认参数，不得默认使用 `--force`。

#### Scenario: 手动续期已有证书
- **WHEN** 管理员对已扫描证书提交续期
- **THEN** 创建后台任务执行对应 `acme.sh --renew` 命令并可轮询结果

#### Scenario: 强制重签确认
- **WHEN** 请求未显式携带强制重签确认
- **THEN** 不向 acme.sh 传递 `--force`，仅按正常续期流程执行
