## Why

管理员目前只能通过配置文件调整 Cookie 安全标记和会话时长，运行中的控制台没有对应入口。提供受限的在线配置编辑可减少手工改文件和重启操作，同时避免暴露或修改其他敏感、启动期配置。

## What Changes

- 在配置页允许编辑 `cookie_secure` 和 `session_ttl_hours`，数字值在失去焦点后自动保存。
- 新增专用配置 API，仅读取和更新这两个允许编辑的字段。
- 保存成功后原子写回 TOML 并热更新运行时设置；新建会话采用新时长，现有会话保留创建时的过期时间。
- 管理员口令继续使用现有专用入口；监听地址、Docker 参数、账号和口令散列不开放编辑。

## Capabilities

### New Capabilities
- `runtime-config-settings`: 受限的运行时配置读取、更新与配置页交互。

### Modified Capabilities

## Impact

- 后端 `src/api/config.rs`、`src/config.rs`、`src/state.rs` 与会话存储。
- 前端 `web/src/views/Settings.vue`。
- 无新增依赖；新增 API 继续使用现有认证与 CSRF 中间件。
