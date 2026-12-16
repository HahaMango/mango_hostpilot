## Why

HostPilot 目前缺少 Nginx 管理入口，管理员需要登录主机才能查看或修改主配置并执行平滑重载。增加单文件配置管理可以把常用操作纳入现有运维控制台，同时继续由管理员显式决定何时 reload。

## What Changes

- 增加 Nginx 主菜单及单一“配置”子页；配置文件不存在时禁用菜单。
- 提供查看、编辑当前 Nginx 主配置文件及手动执行 reload 的能力。
- 在 HostPilot 运行时配置中增加 Nginx 配置文件路径，默认 `/etc/nginx/nginx.conf`，并可在现有“配置”页修改。
- 对旧版 HostPilot 配置文件缺少新字段的情况使用默认路径。

## Capabilities

### New Capabilities
- `nginx-config-management`: 单个 Nginx 主配置文件的读取、编辑、可用性状态及手动 reload。

### Modified Capabilities
- `runtime-config-settings`: 允许管理员读取和持久化更新 Nginx 配置文件路径。
- `host-overview`: 系统信息增加 Nginx 配置文件可用性，供导航菜单同步禁用状态。

## Impact

- 后端：配置模型与原子持久化、运行时状态、系统信息及新增 Nginx API。
- 前端：HostPilot“配置”页增加路径设置；导航增加 Nginx 菜单；增加单文件编辑页。
- 系统操作：后端以参数数组执行 Nginx reload，不经 shell；受登录和 CSRF 中间件保护。
