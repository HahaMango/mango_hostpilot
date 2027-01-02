# acme-dns-credentials Specification

## Purpose
维护常见 DNS API provider 目录，并将管理员提交的凭据安全写入 acme.sh 的 account.conf。

## Requirements

### Requirement: DNS API provider 目录
系统 SHALL 提供受登录会话保护的 `GET /api/acme/dns/providers`，返回后端维护的常见 DNS API provider 列表及其字段名称和是否已配置状态。响应 MUST NOT 包含任何完整凭据值，只可返回脱敏提示或已配置标记。

#### Scenario: 查询 provider 列表
- **WHEN** 已登录管理员请求 `GET /api/acme/dns/providers`
- **THEN** 返回 200，包含 provider 标识、中文名称、字段列表和 `configured` 状态

#### Scenario: 不泄露凭据
- **WHEN** 查询 provider 列表或单个 provider 状态
- **THEN** 响应中不包含完整的 key、secret 或其他凭据原文

### Requirement: 配置 DNS API 凭据
系统 SHALL 提供受登录会话和 CSRF 保护的 `PUT /api/acme/dns/providers/{id}`，将管理员提交的凭据安全写入 `account.conf`，并支持清空。写入 MUST 保留其他已有配置行、使用原子替换并保持文件权限 0600；对会被 shell source 的值 MUST 做安全转义并拒绝换行或控制字符。写入失败时 MUST 不破坏原文件。

#### Scenario: 保存有效凭据
- **WHEN** 管理员为已支持的 provider 提交完整的 key/secret 等字段
- **THEN** 接口更新 `account.conf` 中对应环境变量，返回成功且之后查询显示已配置

#### Scenario: 清空凭据
- **WHEN** 管理员提交空值以清除某个 provider 的凭据
- **THEN** 接口移除对应配置项且文件其余内容与其他 provider 凭据保持不变

#### Scenario: 拒绝危险字符
- **WHEN** 提交的凭据包含换行、控制字符或其他无法安全转义的内容
- **THEN** 接口返回中文参数错误且不修改 `account.conf`

#### Scenario: 拒绝未知 provider
- **WHEN** 请求的 provider 不在后端目录中
- **THEN** 接口返回 404 或中文参数错误且不修改文件

#### Scenario: 文件写入失败
- **WHEN** `account.conf` 无法原子替换或权限设置失败
- **THEN** 接口返回中文错误，原文件内容保持不变
