# host-overview Specification

## Purpose
汇总主机基础信息以及 systemd、Docker 与 Nginx 的聚合状态，供概览页展示；部分数据源不可用时仍返回可用的其余信息。

## Requirements

### Requirement: 主机基础信息
系统 SHALL 返回主机名、操作系统与内核版本、uptime、systemd 版本、Docker 版本与 Docker daemon 可达性、当前 Nginx 配置文件是否存在，以及 acme.sh 是否可管理。

#### Scenario: Docker 可用
- **WHEN** 已认证客户端请求 `GET /api/system/info` 且 Docker socket 可访问
- **THEN** 返回 200，`docker` 字段包含版本且 `available` 为 true

#### Scenario: Docker 不可用
- **WHEN** `/var/run/docker.sock` 不存在或 daemon 无响应
- **THEN** 仍返回 200，`docker.available` 为 false 并附带简短原因，systemd 部分信息不受影响

#### Scenario: systemd 信息读取失败
- **WHEN** `systemctl --version` 执行失败
- **THEN** 返回 200，`systemd.available` 为 false，其余字段照常返回

#### Scenario: Nginx 配置文件存在
- **WHEN** 当前配置路径指向存在的普通文件
- **THEN** 响应中的 `nginx.available` 为 true

#### Scenario: Nginx 配置文件不存在
- **WHEN** 当前配置路径指向的文件不存在
- **THEN** 响应仍返回 200 且 `nginx.available` 为 false，不影响其他主机信息

#### Scenario: acme.sh 可用
- **WHEN** 当前 `acme_path` 目录下存在可执行的 `acme.sh`，且该目录存在 `account.conf` 与 `dnsapi/`
- **THEN** 响应中的 `acme.available` 为 true

#### Scenario: acme.sh 不可用
- **WHEN** `acme_path` 目录、`<acme_path>/acme.sh` 不存在或不可执行，或缺少必要文件/目录
- **THEN** 响应仍返回 200 且 `acme.available` 为 false，不影响其他主机信息；前端禁用 ACME 菜单

### Requirement: 状态汇总
系统 SHALL 提供服务与容器的聚合状态，供概览页展示。

#### Scenario: 汇总内容
- **WHEN** 已认证客户端请求 `GET /api/systemd/summary` 与 `GET /api/docker/summary`
- **THEN** 前者返回失败单元数量与单元总数，后者返回 `running`、`exited`、`paused`、`created` 各状态容器数量
