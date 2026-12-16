## 1. 依赖与配置模型

- [ ] 1.1 `Cargo.toml` 增加 `toml_edit` 依赖
- [ ] 1.2 `src/config.rs`：`password_hash` 增加 `#[serde(default)]`，区分“未设置口令”（缺失/空串/`$2b$12$REPLACE_ME`）与“非法散列”
- [ ] 1.3 `src/config.rs`：实现默认配置路径解析（`std::env::current_exe()` 所在目录的 `config.toml`），替换 `DEFAULT_CONFIG_PATH`
- [ ] 1.4 `src/config.rs`：实现最小配置自动创建（权限 `0600`，目录不可写时返回中文错误并提示 `--config`）

## 2. 口令写入与启动提示

- [ ] 2.1 `src/main.rs`：`hash-password` 复用配置路径解析与自动创建，生成散列后用 `toml_edit` 仅替换 `password_hash`，经同目录临时文件原子写回并保留注释与权限
- [ ] 2.2 `src/main.rs`：`hash-password` 输出改为“已写入 <路径>”，不输出明文口令
- [ ] 2.3 `src/main.rs`：`serve` 在 `ensure_exists` 后加载配置，口令未设置时打印含实际路径与 `hash-password` 完整命令的提示并以非 0 退出

## 3. 文档与脚本适配

- [ ] 3.1 更新 `README.md`、`deploy/config.example.toml`、`deploy/mango_hostpilot.service` 中的默认路径与首次使用流程
- [ ] 3.2 更新 `scripts/e2e.sh`、`scripts/docker-e2e.sh`，改用显式临时 `--config` 并适配 `hash-password` 写回行为

## 4. 验证

- [ ] 4.1 在 WSL 中按“只放二进制”的流程验证：`serve` 生成配置并提示 → `hash-password` 写入 → `serve` 正常启动
- [ ] 4.2 验证 `--config` 显式路径、目录不可写、`password_hash` 缺失/占位符/非法散列及原配置注释保留
- [ ] 4.3 运行 `cargo fmt --check`、`cargo clippy --all-targets` 与 `openspec validate simplify-password-setup`
