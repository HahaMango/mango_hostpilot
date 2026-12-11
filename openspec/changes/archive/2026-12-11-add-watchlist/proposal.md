## Why

主机上的 systemd 服务和 Docker 容器数量较多，列表中全部展示，用户通常只关注自己部署的那几个，每次都要在大列表里查找。需要一种标记（关注）机制，把关注的服务和容器集中到一个页面查看。

## What Changes

- 服务页、容器页每行增加星标按钮，点击切换关注状态；列表本身与过滤条件不变。
- 新增"关注"页面（`/watchlist`），汇总展示所有已关注的 systemd 服务和 Docker 容器，包含类型、状态等信息；点击名称跳转到现有的服务详情页或容器详情页。
- 新增关注数据接口：查询关注列表（附带实时状态）、添加关注、取消关注。
- 关注数据持久化到配置文件所在目录下的 `watchlist.json`。每条记录包含 `kind`、`key`（唯一标识：systemd 为完整单元名，容器为容器名）、`name`（展示名）、`description`（描述）、`added_at`，`(kind, key)` 唯一。
- 开发环境中 `watchlist.json` 需加入 `.gitignore`。

## Capabilities

### New Capabilities
- `watchlist`: 服务与容器的关注标记，包括关注数据的持久化、增删接口，以及关注页面的汇总展示。

### Modified Capabilities
<!-- 无。服务页、容器页仅新增星标按钮，既有需求不变。 -->

## Impact

- 后端：新增 `src/api/watch.rs`，并在 `src/api/mod.rs` 注册路由；新增关注数据的读写模块（临时文件加 rename 写入，Mutex 串行化）；`AppState` 持有关注数据的运行时状态；配置目录由 `--config` 路径推导。
- 前端：`web/src/views/Services.vue`、`web/src/views/Containers.vue` 增加星标按钮；新增 `web/src/views/Watchlist.vue`，并在 `web/src/router/index.ts` 与侧边栏布局中注册。
- 文件系统：配置目录下新增 `watchlist.json`；`.gitignore` 增加对应条目。
- 部署：无新增依赖，systemd 单元无需改动。
