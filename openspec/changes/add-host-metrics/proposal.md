## Why

概览页只能看到服务与容器的状态，无法判断主机当前的 CPU 与内存压力，排查"机器是不是被某个进程拖慢了"时仍要回到 SSH。主机指标与进程榜是日常运维最先需要的信息，应在控制台内直接可见。

采集必须按需进行：只有打开页面时才读取指标，服务端不做后台采样，空闲时不产生 CPU 开销。

## What Changes

- `GET /api/system/info` 新增 `cpu`（使用率、核心数、负载）与 `memory`（总量、已用、可用、使用率、swap）字段；现有字段保持不变。
- 新增 `GET /api/system/processes`，返回进程列表（PID、名称、命令行、用户、CPU%、内存字节数、内存占比），单次上限 1000 条，超出时标记截断。
- 指标在请求到达时采集，使用进程内复用的采样状态计算 CPU 增量；不启动后台任务或定时器。
- 概览页新增“CPU 使用率”“内存使用率”两张卡片，点击跳转资源详情页；卡片数据来自 `/api/system/info`。
- 新增资源详情页 `/resources`：顶部展示 CPU、内存概览，下方为进程表，CPU% 与内存列头可排序，排序状态同步到 URL 查询参数 `sort`。
- 前端仅在页面可见时轮询：标签页切到后台时暂停，回到前台时立即刷新；离开页面时停止轮询。
- 侧边栏新增“资源”入口。

**非目标**：历史曲线与持久化、磁盘与网络指标、进程操作（结束、renice）、告警阈值、多主机。

## Capabilities

### New Capabilities

- `host-metrics`：按需采集主机 CPU 与内存指标（随 `/api/system/info` 返回）、进程列表查询与排序所需字段、资源详情页与概览卡片的展示与刷新行为。

### Modified Capabilities

无。`host-overview` 所在的 `add-hostpilot-mvp` 变更尚未归档，仓库内没有可修改的主规范；`/api/system/info` 的新增字段在 `host-metrics` 中以新增需求描述。

## Impact

- 后端：`Cargo.toml` 新增依赖 `sysinfo`（仅 `system`、`user` feature，关闭默认的 component、disk、network、gpu 等）；`src/state.rs` 增加采样状态（`Mutex<System>`）；`src/api/mod.rs` 的 `system_info` 扩展字段；新增 `src/api/system.rs` 承载进程接口。
- 前端：`web/src/views/Overview.vue` 增加指标卡片；新增 `web/src/views/Resources.vue`；`web/src/router/index.ts` 与 `web/src/layouts/DefaultLayout.vue` 增加路由与导航；新增 `web/src/utils/format.ts` 复用字节与百分比格式化；顶栏与概览的轮询改为页面可见时才运行。
- 运行时：只读 `/proc`，不需要新增权限；进程仍以 root 运行。
- 依赖体积与编译时间略有增加（sysinfo 及其依赖）。
- API 兼容：`/api/system/info` 只新增字段，已有调用方不受影响。
