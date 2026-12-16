## Why

当前首次部署需要手动生成配置、复制示例文件并编辑 `password_hash`，且默认配置路径固定为 `/etc/hostpilot/config.toml`，分发时无法做到“只拿一个二进制即可运行”。希望配置与二进制放在一起，首次运行时自动生成，口令设置直接写回配置。

## What Changes

- 默认配置文件路径从 `/etc/hostpilot/config.toml` 改为当前工作目录下的 `config.toml`（由 `std::env::current_dir()` 推导），`--config` 显式指定仍然优先。
- `serve` 与 `hash-password` 在目标配置文件不存在时自动生成最小配置（`listen`、`username`、`password_hash = ""`，权限 `0600`）。
- **BREAKING** `hostpilot hash-password` 不再只向标准输出打印散列，而是将 bcrypt 散列直接写入配置文件，替换 `password_hash` 项并保留其余配置与注释，采用原子写回。
- `serve` 启动时若 `password_hash` 缺失、为空或为示例占位符，打印可直接执行的操作提示（含对应 `hash-password` 命令）后以非 0 状态退出；其他非法散列仍按非法散列报错。
- 配置文件读取不再将缺失的 `password_hash` 当作 TOML 解析错误，而是按“未设置口令”处理。
- 更新 README、配置示例、systemd unit 示例与 e2e 脚本以适配新的默认路径与写回行为。

## Capabilities

### New Capabilities

无

### Modified Capabilities

- `host-auth`: 口令散列生成方式改为直接写入配置文件；配置路径默认值及口令未设置时的启动提示行为发生变化。

## Impact

- 配置：`src/config.rs` 默认路径改为当前工作目录下的 `config.toml`，`password_hash` 改为可缺省字段；`deploy/config.example.toml`、`README.md`、`deploy/mango_hostpilot.service` 同步更新。
- 入口与认证：`src/main.rs` 增加配置路径解析、最小配置自动创建、口令写入与未设置口令提示；`src/auth/mod.rs` 无需改动。
- 依赖：新增 `toml_edit` 用于保留注释地修改单个配置项，体积小。
- 脚本与验证：`scripts/e2e.sh`、`scripts/docker-e2e.sh` 需显式使用临时 `--config` 适配写回行为。
- 运行环境：需要部署用户对当前工作目录（或 `--config` 所在目录）可写，以生成 `config.toml` 与 `watchlist.json`；systemd 部署需设置固定的 `WorkingDirectory`。
