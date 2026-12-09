## Context

`src/systemd/mod.rs` 中的 `parse_journal_line` 同时服务于历史接口（`history`，`journalctl -o json -n N`）和 SSE 实时流（`stream_args`，`journal_stream`）。当 journald 认为 `MESSAGE` 含有控制字符或非 UTF-8 内容时，会以 `Array<u8>` 形式输出，当前实现逐字节 `as char`，导致中文被拆成 Latin-1 字符。ANSI 颜色码（`\x1b[...m`）也被原样保留。

`time` 字段当前由 `chrono::DateTime::from_timestamp_micros(...).to_rfc3339()` 生成 UTC 字符串，前端直接展示。

`web/src/views/ServiceDetail.vue` 直接展示 `detail.memory_current`（字节字符串）。`web/src/views/Overview.vue` 的 `load()` 由 `useAutoRefresh(load, 3000)` 每 3 秒调用，请求带 `silent: true`，页面没有 loading 状态。

## Goals / Non-Goals

**Goals:**
- 中文日志与含 ANSI 颜色码的日志在历史和实时两条路径上都正确显示。
- 日志时间统一为北京时间。
- 内存以人类可读单位显示，API 仍返回字节数。
- 概览页首次加载与手动刷新有明确的加载反馈，后台轮询不打扰阅读。

**Non-Goals:**
- 不修改 journalctl 调用参数，不改变行数上限或 SSE 事件名。
- 不引入新的日期库或前端工具库。
- 不为时区做可配置化，北京时间为固定 UTC+8。

## Decisions

**1. 解码：字节数组按 UTF-8 解码**
将 `Array<u8>` 收集为 `Vec<u8>`，再用 `String::from_utf8_lossy`。
替代方案：保持逐字节转换并特判中文 → 否决，实现复杂且无法覆盖其他多字节字符。

**2. ANSI 去除放在后端 `parse_journal_line` 中**
使用一个小函数移除 `\x1b[` 起始、以 ASCII 字母结束的 CSI 序列。历史与实时共用该函数，保证一致。
替代方案：在前端用正则去除 → 否决，两处都要改，且 SSE 消费者（其他客户端）会拿到脏数据。
实现时若引入 `regex` 会增加依赖，因此优先手写一个只处理 CSI 的小循环。

**3. 北京时间在后端生成**
用 `FixedOffset::east_opt(8 * 3600)` 转换，并格式化为 `%Y-%m-%d %H:%M:%S%.3f`，输出毫秒（如 `2026-12-08 23:03:07.075`）。毫秒来自 journald 的微秒时间戳，截断到三位。
替代方案：返回 UTC，由前端 `Intl`/dayjs 转换 → 否决，因为 API 消费者（包括 SSE 客户端）也需要一致的展示时间；且项目没有现成的前端日期库。
风险：格式不再带时区后缀。缓解：在 spec 中明确字段含义为北京时间，只用于展示。

**4. 内存格式化在前端完成**
API 保持字节数字符串不变，前端新增 `formatBytes`（参考 `Images.vue` 中的同名函数），`memory_current` 为空、`[not set]` 或 `18446744073709551615`（UINT64_MAX）时显示 `-`。
替代方案：后端返回格式化字符串 → 否决，会破坏 API 的数值语义。

**5. 加载状态**
- 首次加载：`loading` 为 true 时，统计卡和下方两张卡片使用 `v-loading` 遮罩。
- 轮询：不设置遮罩，只在页头显示小的 `el-icon.is-loading`。
- 手动刷新：新增“刷新”按钮，使用 `:loading` 绑定同一个状态。
- 请求失败时（`Promise.allSettled` 完成后）统一清除 loading。

## Risks / Trade-offs

- [`from_utf8_lossy` 会把真正的非法字节变成 `�`] → 日志里偶尔出现替换字符是可接受的，比乱码更易读，不影响其他行。
- [轮询期间 loading 图标闪烁] → 只在请求进行时显示，且尺寸小，不遮挡内容。
- [北京时间字段去掉时区后缀] → 前端只做展示；spec 中写明字段含义，避免其他消费者误解。
- [ANSI 去除不完整，遇到非 CSI 的转义序列] → 只处理 CSI（`ESC [`），其他 ESC 序列在实践中极少见，保留原样。

## Migration Plan

- 部署：后端与前端一起构建发布（`web/dist` 嵌入二进制），重启 `mango_hostpilot.service`。
- 回滚：回退到上一个二进制即可，没有数据迁移。
- 验证：在 WSL 的 systemd 环境中，对包含中文输出和 `systemctl status`（带颜色）的服务查看历史和实时日志；核对时间为北京时间；检查服务详情内存显示为 MB；概览页首次加载与刷新时显示加载状态。

## Open Questions

- 无。时间格式已确定为毫秒级。
