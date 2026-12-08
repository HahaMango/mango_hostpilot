## 1. 依赖与采样状态

- [ ] 1.1 `Cargo.toml` 增加 `sysinfo`，`default-features = false`，启用 `system`、`user`，执行 `cargo check` 通过
- [ ] 1.2 `src/state.rs` 的 `AppState` 增加 `metrics: Mutex<sysinfo::System>` 与上次采样时间，`AppState::new` 中初始化（不启动任何后台任务）
- [ ] 1.3 实现采样辅助函数：按距离上次采样的时间分三档（从未采样或超过 10 秒冷启动、200ms 到 10 秒之间单次刷新、不足 200ms 复用上次结果），在 `spawn_blocking` 中执行

## 2. 后端接口

- [ ] 2.1 `GET /api/system/info` 增加 `cpu`（`usage_percent`、`cores`、`load.one/five/fifteen`）与 `memory`（`total_bytes`、`used_bytes`、`available_bytes`、`used_percent`、`swap_total_bytes`、`swap_used_bytes`）字段；既有字段不变
- [ ] 2.2 指标读取失败时对应字段返回 `null`，接口仍返回 200（手工验证：模拟采样失败不影响 `hostname`、`systemd`、`docker`）
- [ ] 2.3 新增 `src/api/system.rs`，实现 `GET /api/system/processes`，返回 `total`、`truncated` 与进程数组（`pid`、`name`、`cmd`、`user`、`cpu_percent`、`memory_bytes`、`memory_percent`）
- [ ] 2.4 进程列表上限 1000 条，超出时 `truncated` 为 true 且 `total` 为真实总数；CPU% 为单核口径
- [ ] 2.5 在 `src/api/mod.rs` 合并新路由，确认新接口位于认证中间件之后（未登录返回 401）
- [ ] 2.6 `cargo fmt --check`、`cargo clippy --all-targets` 通过

## 3. 前端数据层

- [ ] 3.1 新增 `web/src/utils/format.ts`，提供 `formatBytes`、`formatPercent`，供概览与资源页复用
- [ ] 3.2 新增可见性轮询的组合式函数（如 `web/src/composables/usePolling.ts`）：页面可见时按间隔轮询，`visibilitychange` 时暂停与立即恢复，卸载时清理
- [ ] 3.3 `DefaultLayout.vue` 中顶栏的 `/api/system/info` 轮询改用该组合式函数

## 4. 概览页

- [ ] 4.1 `Overview.vue` 的 `stat-grid` 增加"CPU 使用率"与"内存使用率"卡片，显示百分比、进度条、副标题（核心数与负载 / 已用与总量）
- [ ] 4.2 卡片可点击并支持键盘 Enter；CPU 卡跳转 `/resources?sort=cpu`，内存卡跳转 `/resources?sort=memory`
- [ ] 4.3 指标为 `null` 时显示"—"，卡片仍可点击
- [ ] 4.4 概览页轮询改用可见性轮询组合式函数

## 5. 资源详情页

- [ ] 5.1 `web/src/router/index.ts` 增加 `/resources` 路由（名称 `resources`）
- [ ] 5.2 新增 `web/src/views/Resources.vue`：顶部展示 CPU、内存概览（含 swap）与运行时长
- [ ] 5.3 进程表列：PID、进程名（tooltip 显示完整命令行）、用户、CPU%、内存、内存占比；CPU% 表头注明单核口径
- [ ] 5.4 CPU 与内存列头可排序，前端完成排序，切换排序不发起请求；排序状态与 URL 参数 `sort` 双向同步
- [ ] 5.5 默认自动刷新（3 秒），提供"暂停刷新"/"恢复刷新"与"立即刷新"，刷新时保持排序
- [ ] 5.6 `truncated` 为 true 时表格上方显示提示，并展示真实进程总数
- [ ] 5.7 页面使用可见性轮询组合式函数，离开页面时清理定时器

## 6. 导航

- [ ] 6.1 `DefaultLayout.vue` 侧边栏在"概览"之后增加"资源"入口，路由 `/resources`

## 7. 文档与验证

- [ ] 7.1 `npm --prefix web run build` 通过
- [ ] 7.2 `cargo build --release` 通过
- [ ] 7.3 手工验收：概览卡片数值随负载变化；点击卡片进入对应排序；切换排序不产生新请求（浏览器网络面板确认）
- [ ] 7.4 手工验收：切换到后台标签页后，网络面板中不再有 `/api/system/info` 或 `/api/system/processes` 请求；回到前台立即刷新
- [ ] 7.5 手工验收：离开资源页后不再请求 `/api/system/processes`
- [ ] 7.6 空闲验收：无页面打开时，服务进程 CPU 占用接近 0（`top -p <pid>` 观察）
- [ ] 7.7 更新 `README.md` 中功能列表，补充主机指标与资源页说明
