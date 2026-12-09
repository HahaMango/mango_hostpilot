# console-feedback Specification

## Purpose
控制台界面的数值显示与加载反馈规则，包括字节数值的人类可读格式以及概览页的加载状态。

## Requirements

### Requirement: 字节数值人类可读显示
控制台 SHALL 将内存等字节数值以 B、KB、MB、GB 单位显示，保留一位小数（如 `359890944` 显示为 `343.2 MB`）。API 响应 SHALL 继续返回原始字节数。

#### Scenario: 服务内存占用
- **WHEN** 服务详情页展示 `memory_current` 为 `359890944`
- **THEN** 页面显示 `343.2 MB`

#### Scenario: 内存不可用
- **WHEN** `memory_current` 为空、`[not set]` 或 `18446744073709551615`
- **THEN** 页面显示 `-`

### Requirement: 概览页加载反馈
概览页 SHALL 在数据加载期间提供可见的加载状态，且不因后台轮询而遮挡已显示的内容。

#### Scenario: 首次加载
- **WHEN** 用户打开概览页，数据尚未返回
- **THEN** 统计卡片与系统信息区域显示加载遮罩，数据返回后遮罩消失

#### Scenario: 后台轮询
- **WHEN** 每 3 秒自动刷新发起请求
- **THEN** 页头显示小型加载指示，已显示的数据保持可见，不出现遮罩

#### Scenario: 手动刷新
- **WHEN** 用户点击概览页的“刷新”按钮
- **THEN** 按钮进入加载状态直到请求完成

#### Scenario: 请求失败
- **WHEN** 概览页的请求失败
- **THEN** 加载状态被清除，不会一直显示转圈
