## 1. 配置

- [ ] 1.1 在 `src/config.rs` 新增 `nginx_conf` 字段，缺省值 `/etc/nginx/nginx.conf`
- [ ] 1.2 在 `deploy/config.example.toml` 中补充 `nginx_conf` 示例与说明

## 2. 后端模块

- [ ] 2.1 新建 `src/nginx/mod.rs`：读取主配置（带 1 MB 上限）
- [ ] 2.2 实现临时文件写入与 `nginx -t -c <临时文件>` 校验（参数数组调用）
- [ ] 2.3 实现备份（`<name>.bak.<时间戳>`）、备份数量上限 10 与原子 rename 替换
- [ ] 2.4 实现 `systemctl reload nginx`，失败时回滚到最近备份并再次 reload
- [ ] 2.5 nginx 不可用或配置路径不存在时返回 503，启动不失败

## 3. 后端接口

- [ ] 3.1 新建 `src/api/nginx.rs` 并在 `src/api/mod.rs` 注册路由
- [ ] 3.2 实现 `GET /api/nginx/config`
- [ ] 3.3 实现 `PUT /api/nginx/config`（校验、保存、reload）
- [ ] 3.4 实现 `POST /api/nginx/test` 与 `POST /api/nginx/reload`
- [ ] 3.5 统一错误为 `AppError`，校验失败返回 `nginx -t` 输出

## 4. 前端

- [ ] 4.1 新建 `web/src/views/Nginx.vue`：多行编辑器、校验、保存并重载、仅重载按钮
- [ ] 4.2 在 `web/src/router/index.ts` 注册路由，在侧边栏菜单新增 Nginx 项
- [ ] 4.3 展示 `nginx -t` 错误输出（截断到前若干行，不整页渲染超长内容）

## 5. 验证

- [ ] 5.1 `cargo fmt --check`、`cargo clippy --all-targets`、`cargo build --release` 通过
- [ ] 5.2 手动验证：语法错误不修改原文件；正常保存生成备份；reload 失败自动回滚
- [ ] 5.3 备份超过 10 份时自动清理最旧备份
- [ ] 5.4 在 `scripts/e2e.sh` 中补充 nginx 接口的 curl 验证（替换常量后执行）
