## Why

服务详情页和概览页在实际使用中暴露了四个展示问题：中文日志显示为乱码，日志时间是 UTC 而不是北京时间，内存占用只显示原始字节数，首页请求期间没有任何加载反馈。这些问题让运维人员读错日志时间、难以判断内存规模，也容易误以为页面卡死。

日志乱码的根因是 `parse_journal_line` 把 journald 返回的字节数组逐字节按 Latin-1 解码，中文被拆坏；同时日志中的 ANSI 颜色控制码（如 `\x1b[2m`）原样显示为方框和 `[2m`。

## What Changes

- 修复日志解码：journald 以字节数组返回的 `MESSAGE` 按 UTF-8 解码，无法解码的字节使用替换字符，不再逐字节按 Latin-1 转换。
- 去除日志消息中的 ANSI 转义序列，历史接口与实时流行为一致。
- 日志时间戳以北京时间（UTC+8）输出，格式为 `YYYY-MM-DD HH:mm:ss.SSS`（精确到毫秒）。
- 服务详情页“内存占用”以 B / KB / MB / GB 人类可读单位显示（如 `359890944` 显示为 `343.2 MB`）；`MemoryCurrent` 不可用时显示 `-`。接口仍返回字节数，不做破坏性变更。
- 概览页首次加载时显示加载遮罩；后续每 3 秒的自动刷新只显示小型加载指示，不遮挡内容；请求失败后清除加载状态。
- 概览页增加手动“刷新”按钮，点击时显示加载状态，与其他列表页保持一致。

非目标：不改变日志条数上限（200 行历史、2000 行前端缓存），不新增日志筛选，不改动 `add-host-metrics` 变更中的内容。

## Capabilities

### New Capabilities
- `console-feedback`: 控制台展示约定，包括内存等字节数值的人类可读单位显示，以及概览页的加载状态与手动刷新。

### Modified Capabilities
- `log-streaming`: 历史日志与 SSE 实时日志的时间戳改为北京时间；`MESSAGE` 需按 UTF-8 正确解码（含非 UTF-8 字节数组形式）；消息中的 ANSI 转义序列被去除。

## Impact

- 后端：`src/systemd/mod.rs` 的 `parse_journal_line`（解码、ANSI 去除、时区转换）；历史接口与 `src/api/stream.rs` 的实时流共用该函数，无需分别修改。
- 前端：`web/src/views/ServiceDetail.vue`（内存格式化）、`web/src/views/Overview.vue`（加载状态与刷新按钮）。
- API：响应字段结构不变，`time` 字段由 RFC3339 UTC 变为北京时间字符串，前端仅用于展示，无其他消费方。
- 依赖：无新增依赖，使用已有的 `chrono` 固定偏移（`FixedOffset`）。
- 验证：`cargo clippy --all-targets`、`cargo build --release`、`npm --prefix web run build`，并在 WSL 的 systemd 服务上检查中文日志与时间显示。
