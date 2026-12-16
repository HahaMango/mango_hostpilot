## 1. 后端配置与 Nginx 能力

- [x] 1.1 为 HostPilot 配置增加默认 `/etc/nginx/nginx.conf` 的 `nginx_config_path`，支持旧配置缺省回退，并实现校验和原子持久化更新。
- [x] 1.2 扩展受保护的运行时配置 API，读取、更新路径并在写入成功后即时更新运行时状态。
- [x] 1.3 增加单文件 Nginx API：读取和保存当前配置文件，校验普通文件与 1 MiB 上限，不接受客户端文件路径。
- [x] 1.4 增加显式 reload API，以参数数组执行 `nginx -s reload -c <当前路径>`，反馈执行失败。
- [x] 1.5 在 `/api/system/info` 中报告当前 Nginx 配置文件是否存在，并在路径更新后反映新状态。

## 2. Web 界面

- [x] 2.1 在现有 HostPilot“配置”页增加 Nginx 配置路径输入，失焦自动保存并恢复失败的输入。
- [x] 2.2 在导航增加 Nginx 主菜单及单一“配置”子页；依据系统信息禁用/启用菜单，并在路径保存后刷新状态。
- [x] 2.3 实现 Nginx 配置编辑页，支持查看、编辑、显式保存及手动 reload，并以中文反馈操作结果。
- [x] 2.4 调整配置编辑器边框与滚动条布局，避免原生滚动条贴住圆角边框。

## 3. 验证与配置说明

- [x] 3.1 更新 `deploy/config.example.toml`，说明 `nginx_config_path` 默认值及用途。
- [x] 3.2 构建前端并运行 `cargo fmt --check`、`cargo clippy --all-targets` 和 `cargo build --release`。
