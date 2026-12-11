## Context

HostPilot 目前在 `/api/systemd/units` 和 `/api/docker/containers` 中列出全部服务与容器，没有任何个性化筛选。后端无持久化存储，所有状态都实时取自 systemd 与 Docker。配置文件由 `--config` 指定，默认 `/etc/hostpilot/config.toml`，进程以 root 运行。

## Goals / Non-Goals

**Goals:**
- 用户可对 systemd 服务和 Docker 容器做关注标记，并在关注页集中查看其实时状态。
- 关注数据持久化到配置文件所在目录下的 `watchlist.json`，重启不丢失。
- 关注页的详情直接复用现有的服务详情页与容器详情页。

**Non-Goals:**
- 不支持定时器、镜像、网络、卷等其他资源类型。
- 不做备注编辑、分组、通知告警。
- 不做多用户隔离，关注数据全局共享（系统只有一个登录账号）。
- 不改变服务页、容器页的列表内容与过滤条件。

## Decisions

**1. 数据存储位置：配置文件所在目录**
- 路径为 `config_path.parent()/watchlist.json`，启动时由 `serve` 传入的配置路径推导，不新增配置项。
- 备选：新增 `work_dir` 配置项。未采用，因为目前只有一个数据文件，额外配置项增加复杂度；后续需要时再拆分。
- 开发环境 `config.dev.toml` 位于项目根目录，`watchlist.json` 需加入 `.gitignore`。

**2. 数据结构**
```json
[
  { "kind": "systemd", "key": "nginx.service", "name": "nginx", "description": "Web 反向代理", "added_at": "2026-12-11T10:00:00+08:00" }
]
```
- `kind` 取值 `systemd` | `docker`。
- `key` 为唯一标识：systemd 为完整单元名，docker 为容器名（不带前导 `/`）。`(kind, key)` 唯一。
- `name` 为展示名：systemd 去掉 `.service` 后缀，docker 与 key 相同。
- `description` 为可选描述：添加时自动取系统描述（systemd 的 `Description` 属性，容器取镜像名），允许后续手动修改。
- 文件为 JSON 数组，不加外层版本包装。

**3. 写入与并发**
- 写入：序列化到同目录临时文件，`fsync` 后 `rename` 覆盖，保证断电时文件要么是旧版本要么是新版本。
- 并发：`AppState` 持有 `tokio::sync::Mutex<Vec<WatchItem>>`，所有读改写在锁内完成。内存副本为准，每次变更后整体写回文件。
- 启动时读取：文件不存在视为空列表；解析失败时打印中文警告并以空列表启动，不覆盖原文件，避免误删用户数据。

**4. 接口设计**
- `GET /api/watch`：返回关注列表，并为每项实时查询状态（systemd 调用现有 `show`，容器调用现有 `inspect`）。查询不到的项返回 `missing: true`，不从列表中删除。
- `PUT /api/watch/{kind}/{key}`：添加关注，请求体可选携带 `description`。已存在则幂等返回 200。
- `DELETE /api/watch/{kind}/{key}`：取消关注，不存在也返回 204。
- `kind` 非法返回 400。systemd 的 `key` 先经过 `Systemd::validate_unit` 校验。
- 非 GET 请求沿用现有 CSRF 中间件，无需额外处理。

**5. 容器重命名的处理**
- 当前按名称匹配。容器改名后关注项显示"不存在"，用户可取消后重新关注。
- 备选：额外存 `container_id` 作为兜底。暂不采用，留作后续改进。

**6. 前端**
- 服务页、容器页每行增加星标按钮（`el-icon` Star / StarFilled），点击调用 PUT 或 DELETE，成功后更新本地状态，不重新拉取列表。
- 关注页 `web/src/views/Watchlist.vue` 使用一张 `el-table`，同时列出两类资源，列为：类型、名称、描述、状态、子状态/状态说明、操作。名称点击跳转到 `/services/:name` 或 `/containers/:id`，取消关注按钮位于操作列。
- 关注页通过 `GET /api/watch` 一次性获取全部数据，并使用 `useAutoRefresh` 定时刷新。
- 容器详情路由使用容器 ID，关注页需先从接口结果中取到 ID 再跳转；因此 `GET /api/watch` 返回的容器项需携带 `id` 字段。

## Risks / Trade-offs

- [配置目录不可写] → 启动时检查可写性，不可写则启动失败并给出中文提示；文件写入失败时接口返回 500 并保留内存中的旧状态。
- [文件被手动编辑导致格式错误] → 解析失败时以空列表启动并记录警告，不覆盖原文件；下一次写入会覆盖，需在日志中说明。
- [容器改名导致关注失效] → 显示"不存在"，用户可手动重新关注；后续可引入 `container_id` 兜底。
- [查询状态的开销] → 关注项数量通常很少，逐项查询可接受；若增长再改为批量查询。

## Migration Plan

- 新功能，无数据迁移。首次启动时 `watchlist.json` 不存在，视为空列表。
- 回滚：删除 `watchlist.json` 与对应路由即可，不影响现有功能。

## Open Questions

- 无。
