## Why

运维人员需要在控制台内查看和修改 nginx 主配置，并在修改后安全地重新加载，而不必登录服务器手动编辑。直接编辑生产配置容易因语法错误导致服务中断，需要校验、备份与回滚机制。

## What Changes

- 新增 Nginx 菜单页面，展示并编辑主配置文件内容。
- 主配置路径通过项目配置 `nginx_conf` 指定，默认 `/etc/nginx/nginx.conf`。
- 保存前执行 `nginx -t -c <临时文件>` 校验；校验失败则不改动原文件。
- 保存时备份旧文件（备份数量设上限），替换后执行 `systemctl reload nginx`，reload 失败则回滚。
- 提供单独的 reload 操作入口。
- 不处理 `include` 引入的文件，仅管理主配置文件本身。
- 证书查看、到期提醒、阿里云免费证书申请与替换不在本变更范围内，留待后续变更。

## Capabilities

### New Capabilities
- `nginx-config`: 主配置文件的读取、校验、保存、备份、回滚与 reload。

### Modified Capabilities
无。

## Impact

- 配置：`src/config.rs` 新增 `nginx_conf` 字段（含默认值）；`deploy/config.example.toml` 同步更新。
- 后端：新增 `src/api/nginx.rs` 路由与 `src/nginx/` 模块（调用 `nginx -t` 与 `systemctl reload`，均以参数数组方式执行，不经过 shell）。
- 前端：新增 Nginx 页面与菜单项（`web/src/views/Nginx.vue`、路由与侧边栏）。
- 权限：进程以 root 运行，写入范围仅限配置中指定的单个文件。
- 依赖：无新增 crate 依赖。
