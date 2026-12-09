## 1. 后端日志解码与格式

- [x] 1.1 在 `src/systemd/mod.rs` 的 `parse_journal_line` 中，将 `MESSAGE` 字节数组收集为 `Vec<u8>` 并用 `String::from_utf8_lossy` 解码，去掉逐字节 `as char`
- [x] 1.2 添加 ANSI CSI 转义序列去除函数（处理 `ESC [ ... 终止字母`），在解码后应用于消息
- [x] 1.3 将 `time` 字段改为 UTC+8（`FixedOffset::east_opt(8 * 3600)`），格式化为 `%Y-%m-%d %H:%M:%S%.3f`（毫秒）
- [x] 1.4 确认 `history` 与 `journal_stream` 都经过 `parse_journal_line`，无需另行修改

## 2. 服务详情内存显示

- [x] 2.1 在 `web/src/views/ServiceDetail.vue` 中新增 `formatBytes` 函数（B / KB / MB / GB，保留一位小数），参考 `Images.vue` 的实现
- [x] 2.2 “内存占用”使用 `formatBytes` 显示；`memory_current` 为空、`[not set]` 或 `18446744073709551615` 时显示 `-`

## 3. 概览页加载反馈

- [x] 3.1 在 `web/src/views/Overview.vue` 中新增 `loading` 状态，`load()` 开始时置为 true、结束时在 `finally` 中清除
- [x] 3.2 首次加载时，统计卡片与下方两张卡片使用 `v-loading` 遮罩；轮询期间不显示遮罩
- [x] 3.3 页头增加小型加载指示（`el-icon.is-loading`），仅在请求进行中显示
- [x] 3.4 页头增加“刷新”按钮，使用 `:loading` 绑定同一状态，点击后调用 `load()`

## 4. 构建与验证

- [x] 4.1 执行 `npm --prefix web install` 与 `npm --prefix web run build`
- [x] 4.2 执行 `cargo fmt --check`、`cargo clippy --all-targets`、`cargo build --release`
- [x] 4.3 在 WSL systemd 环境中，核对服务详情的中文日志、ANSI 颜色码去除、北京时间与历史/实时两条路径一致
- [x] 4.4 核对服务详情内存显示为 MB，概览页首次加载遮罩、轮询小图标与手动刷新按钮正常工作
