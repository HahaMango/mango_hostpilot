## 1. 配置目录与存储

- [x] 1.1 在 `src/config.rs` 或 `src/state.rs` 中由配置路径推导 `watchlist.json` 路径，并在启动时检查配置目录可写
- [x] 1.2 新增关注数据模块：定义 `WatchItem`（`kind`、`key`、`name`、`description`、`added_at`），实现读取（文件缺失为空、解析失败打警告并保留原文件）
- [x] 1.3 实现原子写入（同目录临时文件、fsync、rename）
- [x] 1.4 在 `AppState` 中加入 `tokio::sync::Mutex` 保护的关注列表，启动时加载
- [x] 1.5 `.gitignore` 增加 `watchlist.json`

## 2. 后端接口

- [x] 2.1 新增 `src/api/watch.rs`，实现 `GET /api/watch`，systemd 项复用 `show` 查询，容器项复用 `inspect` 查询，查不到标记 `missing: true`，Docker 不可用时仅容器项失败
- [x] 2.2 实现 `PUT /api/watch/{kind}/{key}`，幂等添加；systemd 的 `key` 经 `Systemd::validate_unit` 校验；systemd 项自动取 `Description`，容器项取镜像名
- [x] 2.3 实现 `DELETE /api/watch/{kind}/{key}`，不存在也返回 204
- [x] 2.4 `kind` 非法返回 400，在 `src/api/mod.rs` 注册路由
- [x] 2.5 运行 `cargo fmt --check` 与 `cargo clippy --all-targets`

## 3. 前端星标按钮

- [x] 3.1 `web/src/views/Services.vue` 每行增加星标按钮，调用 PUT/DELETE，失败时恢复状态并提示
- [x] 3.2 `web/src/views/Containers.vue` 每行增加星标按钮，行为同 3.1
- [x] 3.3 星标状态来源：列表加载时从 `GET /api/watch` 获取已关注集合，切换后更新本地集合，不重新拉取列表

## 4. 关注页

- [x] 4.1 新增 `web/src/views/Watchlist.vue`，表格列为类型、名称、描述、状态、子状态/状态说明、操作
- [x] 4.2 名称点击跳转：服务到 `/services/:name`，容器到 `/containers/:id`
- [x] 4.3 操作列提供取消关注，并使用 `useAutoRefresh` 定时刷新
- [x] 4.4 空列表显示"暂无关注"提示
- [x] 4.5 在 `web/src/router/index.ts` 注册 `/watchlist` 路由，并在 `DefaultLayout.vue` 侧边栏增加菜单项

## 5. 文档与校验

- [x] 5.1 `deploy/config.example.toml` 或部署文档中说明关注数据文件位置
- [x] 5.2 `npm --prefix web run build` 后执行 `cargo build --release`
- [x] 5.3 手动验证：添加服务与容器关注、重启后保留、取消关注、关注页跳转详情、删除容器后显示"不存在"
