## ADDED Requirements

### Requirement: 主配置路径可配置
系统 SHALL 通过配置项 `nginx_conf` 指定 nginx 主配置文件路径，缺省值为 `/etc/nginx/nginx.conf`。

#### Scenario: 使用缺省路径
- **WHEN** 配置文件未设置 `nginx_conf`
- **THEN** 系统使用 `/etc/nginx/nginx.conf` 作为主配置路径

#### Scenario: 使用自定义路径
- **WHEN** 配置文件设置了 `nginx_conf`
- **THEN** 系统使用该路径读取和保存主配置

### Requirement: 读取主配置
系统 SHALL 提供接口返回主配置文件的完整文本内容。文件大小超过 1 MB 时 SHALL 返回错误而不是截断内容。

#### Scenario: 读取成功
- **WHEN** 已登录用户请求主配置
- **THEN** 系统返回文件内容

#### Scenario: 文件过大
- **WHEN** 主配置文件超过 1 MB
- **THEN** 系统返回错误，不返回部分内容

#### Scenario: 文件不存在
- **WHEN** 主配置路径不存在或不可读
- **THEN** 系统返回 503 错误并说明原因

### Requirement: 保存前校验
系统 SHALL 在保存前将新内容写入同目录临时文件，并执行 `nginx -t -c <临时文件>` 校验。校验失败时 SHALL NOT 修改原主配置文件。

#### Scenario: 语法校验失败
- **WHEN** 用户提交的内容未通过 `nginx -t`
- **THEN** 系统返回 `nginx -t` 的错误输出，原主配置文件内容与修改时间保持不变

#### Scenario: 仅校验
- **WHEN** 用户请求校验但不保存
- **THEN** 系统执行校验并返回结果，不替换原文件，不 reload

### Requirement: 保存并重载
系统 SHALL 在校验通过后先备份原文件，再以原子方式替换主配置，然后执行 `systemctl reload nginx`。

#### Scenario: 保存并重载成功
- **WHEN** 校验通过且 reload 成功
- **THEN** 原文件被备份为 `<name>.bak.<时间戳>`，主配置替换为新内容，系统返回成功

#### Scenario: reload 失败时回滚
- **WHEN** 替换后 `systemctl reload nginx` 返回非零退出码
- **THEN** 系统用最近备份还原主配置，再次执行 reload，并返回失败原因

#### Scenario: 回滚失败
- **WHEN** 还原或再次 reload 失败
- **THEN** 系统返回明确错误，保留备份文件，不再尝试其他操作

### Requirement: 备份数量上限
系统 SHALL 只保留最近 10 份备份文件，超出时删除最旧的备份。

#### Scenario: 超过上限
- **WHEN** 备份数量达到 10 份后又产生一份新备份
- **THEN** 系统删除最旧的一份备份

### Requirement: 单独重载
系统 SHALL 提供仅执行 `systemctl reload nginx` 的接口，不修改任何文件。

#### Scenario: 手动重载
- **WHEN** 用户请求仅重载
- **THEN** 系统执行 reload 并返回结果

### Requirement: 安全约束
系统 SHALL 只读写 `nginx_conf` 指定的文件，请求参数 SHALL NOT 允许指定其他路径。所有 nginx 与 systemctl 调用 SHALL 使用参数数组，不经过 shell。非 GET 请求 SHALL 通过现有 CSRF 校验。

#### Scenario: 请求携带其他路径
- **WHEN** 请求中包含任何路径参数
- **THEN** 系统忽略该参数，仍只操作配置的主配置文件

#### Scenario: 缺少 CSRF 令牌
- **WHEN** 保存或重载请求未携带有效 `X-CSRF-Token`
- **THEN** 系统返回 403
