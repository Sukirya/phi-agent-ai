# 0021. 连接器：安装与授权分离，按实例管理

- 状态：已接受
- 日期：2026-12-13
- 决策者：Sukirya

## 背景

插件可以声明需要外部账号的工具（GitHub、Notion、Slack、数据库、企业服务）。「安装插件」与「授权账号」是两个不同的用户决定：安装一个插件不应自动让它访问任何外部数据，删除连接也不应卸载插件。

## 决定

1. **连接器是插件清单中的一等贡献**：`connectors[]` 声明 id、名称、授权方式、所需 scope、依赖该连接的工具名。
2. **连接与安装分离**：
   - 安装/启用插件只注册能力，不发起授权；
   - 依赖连接器的工具在至少一个连接处于 `connected` 前不进入模型目录；
   - 撤销连接后工具立即从目录消失，插件本身保持安装。
3. **授权方式**：
   - `api_key`：宿主收集字段并保存；
   - `oauth2`：授权码 + PKCE；宿主在本机 loopback 回调（随机端口），也支持粘贴最终跳转 URL/授权码（浏览器无法回调时）；令牌过期时用 refresh token 续期；
   - `custom`：插件实现 `connection.begin/complete/test/revoke`，宿主只负责展示与状态。
4. **多连接实例**：一个连接器可保存多个账号/实例；工具默认使用最近连接且状态健康的实例。连接记录包含 label、account、状态、过期时间与错误，**从不返回密钥**。
5. **凭据存储**：
   - 非敏感元数据在 `<data-dir>/connectors.json`；
   - 敏感字段在 `<data-dir>/secrets/connectors.json`，Unix 下 `0600`，原子写入，不进入日志、事件或视图；
   - OS keychain 适配是后续项，替换范围限制在 `ConnectorStore` 内部。
6. **信任要求**：第三方插件必须先被显式信任，才能发起连接授权。
7. **可见性**：连接器页面展示名称、来源插件、授权方式、scope、每个连接的账号/状态，并提供测试、重新授权、断开与移除。

## 取舍

- 选「宿主管理 OAuth 与密钥」：换来统一的安全边界、撤销与审计；代价是宿主需要理解少量标准协议。
- 保留 `custom` 流程：部分服务需要设备码、签名或特殊回调；宿主只展示插件返回的 URL/字段，不假装理解它。
- 选文件 + 0600 而非立即上 keychain：避免引入平台密钥库依赖与移动端构建风险；在同一用户权限下，文件与浏览器 cookie 的威胁模型相近。keychain 接入时保持 API 不变。
- 选「依赖连接器的工具隐藏」而非「显示但调用失败」：减少模型选择不可用工具与无效调用。

## 后果

- `phi-contracts::plugin` 新增连接器与连接视图 DTO；`phi-plugins::plugin_system::connectors` 实现存储、OAuth 与调用注入。
- 工具调用参数包含 `connection`（id、account、kind、accessToken/fields、meta），只传给提供该工具的插件。
- 设置页新增「扩展 → 连接器」页面；headless 提供 `connectors list|begin|complete|status|disconnect|test`。
- 后续：keychain 适配、每连接实例的选择策略、按工具指定实例。
