# acme-cert-management Specification

## Purpose
扫描 acme.sh 证书目录展示证书元数据，并通过 install-cert 将证书文件安装到目标路径。

## Requirements

### Requirement: 证书列表与有效期展示
系统 SHALL 提供受登录会话保护的 `GET /api/acme/certs`，扫描当前 acme.sh home 下的证书目录并返回分页列表；每个条目 MUST 包含域名/SAN、CA 或 DNS 方式、密钥类型、安装目标路径、创建与下次续期时间、由 `fullchain.cer` 第一段证书解析出的到期时间及剩余天数。系统 MUST NOT 返回或读取私钥文件内容。损坏或缺失证书文件的目录项 MUST 被跳过或标记异常，不得导致整个列表失败。

#### Scenario: 列出已有证书
- **WHEN** 已登录管理员请求 `GET /api/acme/certs` 且 acme.sh home 下存在有效证书目录
- **THEN** 返回 200，包含各证书的域名、到期时间、剩余天数和安装目标等元数据

#### Scenario: 区分 ECC 证书
- **WHEN** 同一域名同时存在 `example.com` 与 `example.com_ecc` 目录
- **THEN** 列表返回两个独立条目并标明各自密钥类型

#### Scenario: 损坏证书目录
- **WHEN** 某个证书目录缺少 `fullchain.cer` 或 conf 无法解析
- **THEN** 其余证书正常返回，该条目被跳过或标记为异常

#### Scenario: 不返回私钥
- **WHEN** 客户端请求证书列表或单个证书详情
- **THEN** 响应中不包含 `.key` 文件内容或任何私钥数据

#### Scenario: 未登录访问
- **WHEN** 未登录客户端请求 `/api/acme/certs`
- **THEN** 接口返回 401

### Requirement: 执行 install-cert
系统 SHALL 提供受登录会话和 CSRF 保护的 `POST /api/acme/certs/{name}/install`，以参数数组执行 `acme.sh --install-cert`，只接受已扫描证书标识和绝对目标路径；请求 MUST NOT 包含自由文本 reload 命令。当请求选择自动重载 Nginx 时，后端 SHALL 生成固定白名单 reload 命令写入证书 conf 供后续自动续期使用，并可立即执行 Nginx reload；未选择时 MUST NOT 覆盖已有 reloadcmd。

#### Scenario: 安装证书到指定路径
- **WHEN** 管理员提交有效证书标识与绝对 key/fullchain/cert/ca 目标路径
- **THEN** 后端以参数数组执行 `--install-cert`，成功后返回中文反馈和有限命令输出

#### Scenario: 选择续期后自动重载
- **WHEN** 管理员勾选“续期后自动重载 Nginx”并提交安装
- **THEN** 后端生成固定白名单重载命令写入 conf，并在当前安装完成后按需重载 Nginx

#### Scenario: 拒绝任意 reload 命令
- **WHEN** 请求试图提交自定义 reload 文本或非常规参数
- **THEN** 接口拒绝请求且不执行 acme.sh

#### Scenario: 拒绝非法路径
- **WHEN** 目标路径为空、相对路径或指向 acme home 内部
- **THEN** 接口返回中文参数错误且不执行安装

#### Scenario: install 与签发并发
- **WHEN** 已有 acme 操作任务正在运行且管理员再次提交安装
- **THEN** 接口返回 409 并且不启动第二个 acme.sh 操作

#### Scenario: acme.sh 执行失败
- **WHEN** `--install-cert` 非零退出
- **THEN** 接口返回 502 中文错误并附带有限长度的关键输出
