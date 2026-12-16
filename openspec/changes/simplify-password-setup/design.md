## Context

HostPilot 目前默认读取 `/etc/hostpilot/config.toml`，首次部署需要手动复制 `deploy/config.example.toml`、运行 `hostpilot hash-password` 再把散列粘贴进配置。`hash-password` 只负责输出散列，`serve` 启动时 `password_hash` 为必填字段，缺失时只得到 TOML 解析错误。

目标是“只拿一个 `hostpilot` 二进制就能用”：配置文件默认位于二进制所在目录，不存在时自动生成，口令设置直接写回文件，未设置口令启动时给出可执行的提示。

## Goals / Non-Goals

**Goals:**

- 只分发二进制即可完成首次配置与启动。
- `serve` 与 `hash-password` 共用同一套默认配置路径解析与自动创建逻辑。
- 写入 `password_hash` 时保留用户已有的其他配置项和注释，且原子替换。
- 口令未设置时给出明确中文提示与可直接运行的命令。

**Non-Goals:**

- 不在 Web 界面提供首次设置口令流程。
- 不支持运行时热加载配置文件。
- 不改变关注数据 `watchlist.json` 位于配置文件同目录的规则。
- 不迁移旧的 `/etc/hostpilot/config.toml`；显式传 `--config` 时保持兼容。

## Decisions

### 默认配置路径：二进制目录下的 `config.toml`

使用 `std::env::current_exe()` 获取可执行文件路径，取父目录拼接 `config.toml`。Linux 上 `/proc/self/exe` 会解析符号链接，因此指向真实二进制所在目录。

- 备选：进程当前工作目录。被 `cd` 和 systemd 工作目录影响，与“单二进制”直觉不符，放弃。
- 备选：`argv[0]`。受 PATH 与相对路径调用影响，不可靠，放弃。
- `--config <path>` 显式指定时完全优先，不自动改写路径。

### 配置缺失与口令未设置的判定

- `Config.password_hash` 改为 `#[serde(default)]`，缺失或空串在解析阶段合法；`validate()` 将缺失/空串/`$2b$12$REPLACE_ME` 判定为“未设置口令”，其他非法值判定为“非法 bcrypt 散列”。
- 在 `config` 模块提供 `ensure_exists(path)`：文件不存在时创建父目录（若需要）并写入最小配置，权限 `0600`；文件存在则不触碰。
- 最小配置只写 `listen`、`username`、`password_hash = ""`，其余依赖默认值。

### 口令写入方式

`hash-password` 生成散列后，用 `toml_edit` 解析目标配置，仅设置 `password_hash` 的值，序列化到同目录临时文件（权限 `0600`），`fsync` 后原子 `rename` 覆盖目标；目标已存在时保留原权限位。若目标不存在，先按最小配置创建再修改。

- 备选：`toml` 反序列化后整体序列化。会丢失注释与格式，放弃。
- 备选：手写文本替换。容易破坏多行字符串或重复键，放弃。
- 命令确认输出改为“口令散列已写入 <路径>”，不再默认输出散列；`scripts/e2e.sh`、`scripts/docker-e2e.sh` 改用临时 `--config`，直接复用生成的配置启动服务。

### 启动提示

`serve` 启动顺序：解析路径 → `ensure_exists` → 加载并校验配置 → 若口令未设置，打印提示并返回错误退出（非 0）。提示包含实际配置文件路径及对应命令，例如：

```
未设置管理员口令，请先运行: /opt/hostpilot/hostpilot --config /opt/hostpilot/config.toml hash-password
```

若 `hash-password` 自身写入失败（目录不可写等），返回中文错误并提示可用 `--config` 指定可写路径。

### 文件系统权限

二进制目录可能不可写（例如安装在 `/usr/local/bin` 且非 root 运行）。此时自动创建失败，错误信息需明确说明目录不可写及 `--config` 用法，不静默回退到其他目录。

## Risks / Trade-offs

- [默认配置跟随二进制目录，升级时替换二进制可能改变配置位置] → 只要用户保持二进制路径稳定即可；部署文档建议固定目录或显式 `--config`。
- [hash-password 输出变化破坏既有脚本] → 同步更新仓库内 e2e 脚本；文档写明新行为。
- [以 root 运行并把二进制放在可写目录，配置权限过宽有泄露风险] → 新建配置固定 `0600`，保留原文件更严格权限。
- [符号链接解析到真实二进制目录而非链接目录] → 文档说明；需要自定义时使用 `--config`。

## Migration Plan

- 已有部署显式传 `--config /etc/hostpilot/config.toml` 时行为不变。
- 未传 `--config` 的部署升级后会在二进制目录生成新的 `config.toml`，需改用 `--config` 或迁移旧配置。
- 回滚只需恢复旧版二进制；自动生成的 `config.toml` 为普通 TOML，无格式不兼容。
