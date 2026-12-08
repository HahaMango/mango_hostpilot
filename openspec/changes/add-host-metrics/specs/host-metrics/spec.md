## ADDED Requirements

### Requirement: 按需采集主机 CPU 与内存指标
系统 SHALL 在 `GET /api/system/info` 响应中返回 `cpu` 与 `memory` 字段。指标 SHALL 仅在请求到达时采集，系统 MUST NOT 启动后台采样任务或定时器。

#### Scenario: 请求返回指标字段
- **WHEN** 已认证客户端请求 `GET /api/system/info`
- **THEN** 返回 200，响应包含 `cpu.usage_percent`、`cpu.cores`、`cpu.load`（`one`、`five`、`fifteen`）、`memory.total_bytes`、`memory.used_bytes`、`memory.available_bytes`、`memory.used_percent`、`memory.swap_total_bytes`、`memory.swap_used_bytes`

#### Scenario: 空闲时不采样
- **WHEN** 没有任何客户端请求 `/api/system/info` 或 `/api/system/processes`
- **THEN** 服务进程不读取 `/proc` 中的 CPU 与进程信息

#### Scenario: 冷启动或长时间未访问时采样
- **WHEN** 进程启动后的第一次请求，或距离上次采样超过 10 秒
- **THEN** 服务先刷新一次，等待约 200ms 后再次刷新，`cpu.usage_percent` 基于该窗口计算，不返回未经增量计算的占位值

#### Scenario: 正常轮询只刷新一次
- **WHEN** 距离上次采样在 200ms 到 10 秒之间（例如页面每 3 秒轮询）
- **THEN** 服务只刷新一次，不额外等待，`cpu.usage_percent` 基于上一次采样至本次请求之间的增量计算

#### Scenario: 短时间内重复请求复用结果
- **WHEN** 距离上次采样不足 200ms（例如多个标签页同时请求）
- **THEN** 服务直接返回上一次的结果，不刷新采样状态

#### Scenario: 指标读取失败时不影响其他字段
- **WHEN** CPU 或内存信息无法读取
- **THEN** `/api/system/info` 仍返回 200，`hostname`、`systemd`、`docker` 等既有字段照常返回，失败的指标字段为 `null`

### Requirement: 进程列表查询
系统 SHALL 提供 `GET /api/system/processes`，返回当前进程列表。每个元素 SHALL 包含 `pid`、`name`、`cmd`、`user`、`cpu_percent`、`memory_bytes`、`memory_percent`。响应 SHALL 包含 `total`（进程总数）与 `truncated`（是否被截断）。

#### Scenario: 返回完整进程列表
- **WHEN** 已认证客户端请求 `GET /api/system/processes` 且进程数不超过 1000
- **THEN** 返回 200，`processes` 包含全部进程，`truncated` 为 false，`total` 等于进程总数

#### Scenario: 超出上限时截断
- **WHEN** 进程数超过 1000
- **THEN** 返回 200，`processes` 包含 1000 条记录，`truncated` 为 true，`total` 为真实进程总数

#### Scenario: 进程 CPU 使用单核口径
- **WHEN** 某进程占用一个完整核心
- **THEN** 其 `cpu_percent` 约为 100，多线程进程可超过 100

#### Scenario: 进程接口需要认证
- **WHEN** 未登录客户端请求 `GET /api/system/processes`
- **THEN** 返回 401

### Requirement: 概览页展示 CPU 与内存卡片
概览页 SHALL 展示"CPU 使用率"与"内存使用率"两张卡片，数据来自 `/api/system/info`。每张卡片 SHALL 可点击，点击后进入资源详情页，且 CPU 卡片携带 `sort=cpu`，内存卡片携带 `sort=memory`。

#### Scenario: 点击 CPU 卡片
- **WHEN** 用户点击"CPU 使用率"卡片
- **THEN** 页面跳转到 `/resources?sort=cpu`

#### Scenario: 点击内存卡片
- **WHEN** 用户点击"内存使用率"卡片
- **THEN** 页面跳转到 `/resources?sort=memory`

#### Scenario: 指标缺失时显示占位
- **WHEN** `/api/system/info` 返回的 `cpu` 或 `memory` 为 `null`
- **THEN** 对应卡片显示"—"，卡片仍可点击

### Requirement: 资源详情页进程表
系统 SHALL 提供路由 `/resources`，页面展示主机 CPU、内存概览与进程表。进程表 SHALL 支持按 CPU% 与内存占用排序，排序状态 SHALL 同步到 URL 查询参数 `sort`（取值 `cpu` 或 `memory`）。排序 SHALL 在前端完成，切换排序不发起新请求。

#### Scenario: 默认按 CPU 排序
- **WHEN** 用户打开 `/resources` 且未带 `sort` 参数
- **THEN** 进程表按 CPU% 降序排列

#### Scenario: 从概览卡片进入时按对应指标排序
- **WHEN** 用户打开 `/resources?sort=memory`
- **THEN** 进程表按内存占用降序排列，内存列头显示排序标记

#### Scenario: 切换排序
- **WHEN** 用户点击 CPU 或内存列头
- **THEN** 进程表按该列降序排列，URL 的 `sort` 参数更新为对应值，且不发起新的进程列表请求

#### Scenario: 截断提示
- **WHEN** `/api/system/processes` 返回 `truncated` 为 true
- **THEN** 页面在表格上方显示提示，说明仅展示前 1000 条，并显示真实进程总数

### Requirement: 资源页自动刷新与暂停
资源页 SHALL 默认每 3 秒自动刷新指标与进程列表，并提供暂停与恢复按钮。刷新时 SHALL 保持当前排序与滚动位置。

#### Scenario: 默认自动刷新
- **WHEN** 用户打开资源页
- **THEN** 页面立即请求一次数据，之后每 3 秒刷新

#### Scenario: 暂停刷新
- **WHEN** 用户点击"暂停刷新"
- **THEN** 页面停止定时请求，按钮变为"恢复刷新"；点击"立即刷新"仍可手动请求一次

### Requirement: 页面不可见时停止轮询
概览页、资源页与顶栏的主机信息轮询 SHALL 仅在页面可见时运行。标签页切换到后台时 MUST 暂停轮询，回到前台时 MUST 立即刷新一次并恢复轮询。离开对应路由时 MUST 清理定时器。

#### Scenario: 切换到后台标签页
- **WHEN** 浏览器标签页变为隐藏（`document.visibilityState` 为 `hidden`）
- **THEN** 所有轮询定时器停止，不再发起 `/api/system/info` 或 `/api/system/processes` 请求

#### Scenario: 回到前台
- **WHEN** 标签页重新变为可见
- **THEN** 立即刷新一次数据，并恢复原有轮询间隔

#### Scenario: 离开资源页
- **WHEN** 用户从 `/resources` 导航到其他页面
- **THEN** 资源页的定时器被清理，不再请求 `/api/system/processes`

### Requirement: 侧边栏入口
侧边栏 SHALL 在"概览"之后提供"资源"入口，点击进入 `/resources`。

#### Scenario: 导航到资源页
- **WHEN** 用户点击侧边栏"资源"
- **THEN** 页面进入 `/resources`，侧边栏高亮"资源"
