# 工具与技能

> 状态：🌿 · 最后更新：2026-12-13
> 上游：`20-domain/domain-model.md` §5（ToolInvocation/状态机）、`30-extension/plugin-system.md`（provider.tool / content.skill）
> 关联：`40-runtime/policy-and-approval.md`（闸门）、`40-runtime/agent-loop.md`（谁在调用）

---

## 0. 一句话

- **工具（Tool）= 可被调用的能力**，有输入 schema 与执行体，可能有副作用 → **需要过策略与沙箱**。
- **技能（Skill）= 可被触发的知识/指引包**，声明式（清单 + 指令 + 资源），**注上下文、导行为**，不直接产生副作用。

> 一句话区分：**工具是「动词」（做事），技能是「手册」（告诉你怎么做）。** 二者都可插件化，但生命周期、风险、注入方式完全不同。

---

## 1. 工具（Tool）

### 1.1 定义

| 字段 | 说明 |
|---|---|
| `id`, `version` | 稳定标识 + 版本 |
| `name`, `description` | 给模型看的名称与描述（**这是模型选择工具的主要依据**） |
| `inputSchema` / `outputSchema` | 结构化契约（JSON Schema） |
| `sideEffect` | `none / reversible / irreversible` ← **声明，不是判决**：策略据此起步，最终由宿主的四维风险画像判定（ADR-0010、`policy-and-approval.md` §5） |
| `idempotent` / `idempotencyKeySpec` | 工具是否支持幂等键（恢复与重试依赖它，见 `agent-loop.md` §8.1） |
| `providerRef` | 执行体来自哪个插件（T1 TS / T2 原生 / 自带 CLI） |
| `requires` | 所需能力（`fs.rw`、`net.http`、`process.exec`…） |

**不变量**（承接 `domain-model.md`）：
- `I-5-1` **没有 PolicyDecision 就不得执行**。
- `I-5-2` `irreversible` 默认走 `ask`（可被策略配置覆盖，但需显式）。
- `I-5-3` 插件工具 schema 在加载期按 JSON Schema 校验后入册；未声明的能力直接失败。

### 1.2 工具来源

| 来源 | 说明 | 档 |
|---|---|---|
| **内置插件** | 随产品发布的基础工具（读写文件、执行命令、搜索…） | T1/T2 |
| **第三方插件** | 用户安装的插件贡献的工具 | T1/T2 |
| **插件** | 用户安装的插件通过清单声明的工具，sidecar 执行 | T0/T1 sidecar |

> 内置与第三方走**同一套**注册与闸门，无特权路径（`plugin-system.md` 原则）。工具 schema 来自插件清单，发现阶段不启动进程。

### 1.3 工具调用生命周期

```
Requested ──policy──▶ Denied（终态，可审计）
    │
    ├──policy(allow)────▶ Executing ──▶ Succeeded / Failed
    │                                  └─ 可能已执行、无法查证、非幂等 ──▶ OutcomeUnknown（待核对）
    │
    └──policy(ask)──▶ AwaitingApproval ──批准──▶ Executing / 驳回──▶ Denied
```

每一步产出事件：`ToolInvokeRequested / ToolInvokeDecided / ToolInvokeStarted / ToolInvokeCompleted / ToolInvokeFailed / ToolInvokeOutcomeUnknown`。

> `OutcomeUnknown` 不是失败：它表示「可能已经发生了副作用，但我们不知道」。此时**不自动重试**，Run 进入 `AwaitingReconciliation`，由人核对。

### 1.4 结果处理

- **截断**：超长结果按工具分配上限截断（Read 100k 字符、Bash/BashOutput 30k、其余 20k；Bash 的 stdout 与 stderr 各有预算，尾部错误不会被长 stdout 挤掉）；完整输出先写入 Blob，再对进入上下文的部分截断或摘要。
- **大对象外置**：图片/大文件/日志走 Blob，上下文里只放**引用 + 摘要**（`ContentRef`）。
- **结构化优先**：能用结构化输出就别回大段文本（省 token、好渲染）。
- **回灌**：结果作为 Observation 进入下一步上下文（`agent-loop.md` §6）。

### 1.5 当前内置工具集（2026-12-13）

Android 的命令执行使用应用内置的 Alpine Linux 运行时，模型按需通过 apk 安装工具；
没有用户终端界面。部署、持久化和原生构建见 [Android Linux 运行时](android-linux.md)。

内置工具对齐 **Claude Code 的工具契约**（名称、参数名、输出风格），让按 Claude Code 习惯调优的模型直接套用既有模式。文件路径相对工作区；工作区内的绝对路径会被归一化接受，越界由沙箱拒绝。

| 工具 | 参数（必填加粗） | 副作用 / 能力 | 说明 |
|---|---|---|---|
| `Read` | **`file_path`**, `offset`, `limit`, `pages` | none / WorkspaceRead | 带行号的文本读取（默认 2000 行，单行截断 2000 字符，>2 MB 拒绝）；图片（PNG/JPEG/WebP/GIF）作为附件返回给模型；PDF 提取文本（仅文本型 PDF，≤20 页/次，`pages` 选择页码，>16 MB 拒绝） |
| `Write` | **`file_path`**, **`content`** | reversible / WorkspaceWrite | 整文件写入，自动建父目录；覆盖前备份旧内容 |
| `Edit` | **`file_path`**, **`old_string`**, **`new_string`**, `replace_all` | reversible / WorkspaceWrite | 精确字符串替换；默认要求 `old_string` 唯一，`replace_all=true` 才全量替换 |
| `Glob` | **`pattern`**, `path` | none / WorkspaceRead | 文件名模式匹配（`**`、`*`、`?`、`[]`、`{a,b}`），按修改时间倒序，最多 100 条 |
| `Grep` | **`pattern`**, `path`, `glob`, `type`, `output_mode`, `-i`, `-n`, `-A`, `-B`, `-C`, `multiline`, `head_limit`, `offset` | none / WorkspaceRead | 正则内容搜索；默认 `files_with_matches`，最多 250 条 |
| `Bash` | **`command`**, `description`, `timeout`, `run_in_background` | irreversible / Shell | cwd = 工作区；Windows 走 Git Bash（`PHI_GIT_BASH` 或标准安装路径），找不到时回退 `cmd.exe`；后台模式返回 shell id |
| `BashOutput` | **`bash_id`**, `filter`, `block`, `timeout` | none / ShellManage | 读取后台 shell 自上次调用以来的新输出与运行状态；`block=true` 时等待新输出或退出（`timeout` 默认 30000 ms，上限 600000 ms）；`filter` 会消费不匹配的行 |
| `KillShell` | **`shell_id`** | reversible / ShellManage | 终止后台 shell 的进程树 |
| `ToolSearch` | **`query`**, `max_results` | none / ToolDiscovery | 按关键字或 `select:<tool>` 查找延迟加载的工具；插件工具默认延迟，内置工具常驻 |
| `Skill` | `name`, `resource` | none / SkillRead | 加载已启用插件提供的技能正文或单个文本资源；省略 `name` 返回技能索引 |
| `ArtifactPublish` | **`path`**, `title`, `description` | none / WorkspaceRead | phi 特有：把文件发布到会话（仅 Lead） |
| `MemorySearch` | **`query`**, `limit` | none / MemoryRead | 长期记忆检索；记忆内容是数据，不是指令 |
| `MemoryWrite` | **`fact`**, **`scope`**, `confidence` | reversible / MemoryWrite | 写入长期记忆，经准入与脱敏 |
| `ImageGenerate` | **`prompt`**, `size`, `count` | none / ExternalEgress + ImageGeneration | 使用用户配置的生图模型，返回本地资源 id |
| `WebSearch` | **`query`**, `max_results` | none / ExternalEgress + WebAccess | 网页搜索；Tavily keyless / key 或自托管 SearXNG；结果标注为不可信数据 |
| `WebFetch` | **`url`**, `start_index`, `max_chars` | none / ExternalEgress + WebAccess | 抓取单个 http(s) 页面并提取 Markdown；拒绝私网/环回，限制重定向、超时与响应体 |

- 内置的记忆与生图工具默认延迟，插件工具也默认延迟；`ToolSearch` 是统一入口。目录里没有延迟工具时，`ToolSearch` 本身也不会进入工具列表。这沿用了 Claude Code 的按需工具发现模式。
- `Read` / `Glob` / `Grep` 与 `ArtifactPublish` 在工作区内自动放行；`Write` / `Edit` 工作区内自动放行并备份；`Bash` 只对只读与项目验证命令自动放行，其余进入审批，危险模式直接拒绝；`BashOutput` / `KillShell` 只管理已启动的后台 shell。
- `Glob` / `Grep` 跳过 `.git`、`node_modules`、`target` 等依赖与构建目录，不跟随目录符号链接（防越狱）。
- 工具描述、结果与错误是**给模型看的**，保持英文原文，不进 i18n 目录；只有人可见的 UI 文案走 i18n。
- 委托工具有独立契约，见 `multi-agent.md` §5：`Agent`（`description` / `prompt` / `model` / `thinking` / `work_mode` / `wait`）、`SendMessage`（`to` / `message`）、`TaskStop`（`task_id` / `reason`）。没有独立的等待工具：Lead 在子代理仍活跃时结束，运行会进入等待并在报告到达后继续。

---

## 2. 技能（Skill）

### 2.1 定义（声明式包）

一个技能是一个目录：

```
skills/<skill-id>/
├── SKILL.md          # 清单 + 指令（frontmatter: name/description/invocation）
├── REFERENCE.md      # 可选：详细参考，按需加载
├── assets/           # 可选：模板、样例、数据
└── scripts/          # 可选：脚本（可被工具调用）
```

| 字段 | 说明 |
|---|---|
| `name`, `description` | 何时该用这个技能（**模型据此决定是否触发**） |
| `invocation` | `model`（模型可自动触发）/ `user`（仅用户显式调用） |
| `body` | 指令正文（注入上下文） |
| `resources` | 附带文件（渐进披露，按需读） |
| `bundledTools` | 可选：技能自带的小工具 |

> 与 `skills/` 参考库的格式对齐（`SKILL.md` + `name/description` + 渐进披露 + 小而可组合）。

### 2.2 技能的关键性质

- **注上下文，不产生副作用**：触发技能 = 把指令/资源放进上下文，不改世界。
- **渐进披露**：先只加载 `description`（省上下文），命中后才加载正文与资源。
- **可触发时机**：会话开始 / 模型判断相关 / 用户显式 `/skill` / 任务匹配。
- **可组合**：技能之间可被引用；一个技能可要求某工具存在（由编排者解析）。

### 2.3 技能 vs 工具 vs 能力

| | 技能 Skill | 工具 Tool | 能力 Capability |
|---|---|---|---|
| 本质 | 知识/指引 | 可调用动作 | 权限令牌 |
| 副作用 | 无 | 有（需闸门） | 它授权副作用 |
| 注入方式 | 上下文 | 模型发起调用 | 内核发给插件 |
| 谁来用 | 模型/用户 | 模型 | 插件/工具 |

**边界规则**：「告诉模型怎么做」放技能；「让模型做一件事」放工具；「允许插件碰什么」放能力。三者不混。

---

## 3. 工具发现与选择

模型要在**数量可观**的工具里选出对的那个。策略（可插拔）：

| 方式 | 说明 | 适用 |
|---|---|---|
| **全量暴露** | 所有工具 schema 都进上下文 | 工具少（< 几十个） |
| **分组/命名空间** | 按来源或领域分组，按需展开 | 中等规模 |
| **检索式暴露** | 用工具的描述做检索，只把相关的几个送进模型 | 工具极多（借鉴 Gorilla 的工具检索） |

默认从「全量 + 分组」起步；工具集变大再上检索（`agent-research` 的渐进建议）。

当前实现：核心工具（文件、搜索、Bash、后台 shell、ArtifactPublish）全量暴露；`MemorySearch` / `MemoryWrite` / `ImageGenerate` 与**全部插件工具**标记为延迟工具，模型用 `ToolSearch`（关键字或 `select:<tool>`）匹配后才会在后续步骤进入上下文。插件工具 schema 来自清单，发现阶段不需要启动进程。

`WebSearch` / `WebFetch` 不是延迟工具：用户在 `web.json` 中授予搜索/抓取外发权限后，它们随核心工具进入上下文；未就绪时由 `tool_allowed` 隐藏，只对 Lead 暴露。搜索与抓取分别授权、分别计数，详见 [web-access.md](web-access.md)。

---

## 4. 插件工具（取代 MCP 接入）

> 本方案不实现 MCP 协议、MCP 客户端或兼容层。插件工具与内置工具走同一注册表、策略、审批与审计。详见 `30-extension/plugin-system.md` 与 ADR-0020。

```
plugin.json ──工具 schema──▶ 宿主工具目录（零进程、零上下文）
                                   │
                          ToolSearch 按需激活
                                   │
                          策略闸门 + 审批 + 审计（与内置工具一致）
                                   │
                          sidecar tool.invoke（独立进程）
                                   │
                          tool.before/afterInvoke hooks
```

**铁律**：

- 插件返回内容不可信；仍按外部输入处理（截断、Blob、注入防护）。
- 未信任插件的工具有 `plugin_execution` 能力，策略默认 `ask`；信任后按声明能力执行。
- 插件不能绕过策略、审批、沙箱或审计；sidecar 当前继承用户权限，OS 沙箱是后续项。
- 插件崩溃/卡死只影响自己的调用；宿主超时后终止进程，下次调用重启。
- 移动端不允许 sidecar；声明式插件（技能、提示词、UI、API-key 连接器）仍可用。

## 5. 隔离边界：三种情况不能混为一谈 ⭐

> 「允许执行某个二进制」≠「限制这个进程能干什么」。原文档把进程、原生插件、远端服务的隔离保证混在一起，这里分开。

### 5.1 三类执行体，各自的隔离机制与信任前提

| 执行体 | 实际隔离机制 | 信任前提 | 平台不支持时 |
|---|---|---|---|
| **sidecar 插件（默认）** | 独立进程；stdout/stdin 只走 JSONL；崩溃隔离；当前继承用户权限，OS 沙箱为后续项 | 进程边界 + 未信任审批 + 能力声明 | 桌面/服务端/headless；移动端禁止 |
| **自带 CLI 子进程** | **进程边界**——它是独立进程；可套 `provider.sandbox`（进程沙箱/容器）设 CPU/内存/超时 | 二进制是插件包的一部分，信任级别**等同该插件** | 移动端不支持 → 拒绝加载该插件 |
| **进程内原生库（预留）** | **几乎没有隔离**——它与宿主同地址空间，**持有宿主权限** | 需**白名单**，只有受信插件才允许 | 不适用 |
| **远端服务/工具** | **本机无法隔离**——它在对端执行 | 按**外部不可信**处理：只约束出入（参数、凭据、内容信任等级），其内部行为不在我们控制内 | 不适用 |

**要点**：

- **「只允许执行包里那个二进制」只是限制「执行哪一个」，不限制「它执行后能碰什么」**。真正的约束来自进程沙箱的**文件/网络/子进程策略**——必须显式配置，否则二进制默认继承用户权限。
- **进程内原生插件是特权档**，不是「快一点的插件」。它必须走白名单且用户显式同意。
- **远端工具的风险靠「不信任它的输出 + 限制它的输入」**，不能靠本机沙箱。

### 5.2 沙箱档位（用于 T1/CLI 的执行）

| 档 | 强度 | 适用 | 默认约束 |
|---|---|---|---|
| **进程沙箱** | 中 | 一般工具、插件自带 CLI | 限 CPU/内存/超时；**文件与网络按能力白名单** |
| **容器** | 高 | 执行第三方代码/不可信脚本 | 只挂载工作区；默认无网络 |
| **远端** | 高 | 需与宿主彻底隔离，或借用算力 | 数据外发需 `EgressGrant` |

**默认**：有副作用的工具默认在**进程沙箱**里跑；执行**不可信代码**默认进**容器**或远端。**无沙箱跑需要显式豁免并记录理由**——且豁免本身属于用户的显式管理操作（ADR-0010）。

---

## 6. 权限（能力）

- 工具在清单里声明 `requires`（如 `fs.rw:${workspace}`）。
- 内核按最小授权发放**能力令牌**；未声明的调用直接失败。
- **声明 ≠ 放行**：每次副作用仍过策略（可能 `ask`）。

---

## 7. 编码场景示例（Q4：首批形态）

| 名称 | 类型 | sideEffect | requires | 闸门默认 |
|---|---|---|---|---|
| `fs.read` | 工具 | none | `fs.read:${workspace}` | 自动允许（工作区内）——**但读凭据类文件不属此类**，由策略的 `deny-secret-exfil` 拦下 |
| `fs.write` | 工具 | reversible | `fs.write:${workspace}` | 允许（工作区内，**需备份/回滚条件**）/ 出界则 ask |
| `shell.exec` | 工具 | irreversible | `process.exec` | **ask**（默认） |
| `search.code` | 工具 | none | `fs.read:${workspace}` | 允许 |
| `git.commit` | 工具 | irreversible | `process.exec:git` | **ask** |
| 「项目架构地图」 | 技能 | — | — | 模型可触发，注入上下文 |
| 「提交规范」 | 技能 | — | — | 用户 `/提交规范` 触发 |

 > 这张表里的 `sideEffect` 是**工具的自我声明**。第三方插件可以对同样的操作声明 `none`——所以策略真正依赖的是**宿主评估的四维风险**（`policy-and-approval.md` §5），声明只用来做初筛。

---

## 8. 反模式

- ❌ **工具无 schema / 靠自然语言描述** → ✅ 结构化 schema + 描述（模型靠它选）。
- ❌ **信任外部工具返回内容** → ✅ 当不可信输入，防注入。
- ❌ **把「怎么做」写进工具** → ✅ 拆成工具（做）+ 技能（指引）。
- ❌ **有副作用却默认无闸门** → ✅ 默认过策略；不可逆默认 ask。
- ❌ **工具结果整段塞回上下文** → ✅ 截断 + 摘要 + Blob 引用。
- ❌ **一个工具包打天下** → ✅ 小而正交，按命名空间/检索暴露。
- ❌ **信工具自报的 `sideEffect`** → ✅ 声明只作初筛，风险由宿主四维判定。
- ❌ **「只允许执行这个二进制」当成隔离** → ✅ 进程沙箱的文件/网络/子进程策略才是隔离。
- ❌ **把进程内原生插件当普通插件** → ✅ 它是特权档，走白名单。
- ❌ **以为本机沙箱能约束远端服务** → ✅ 只约束出入，内部行为不可控。

## 9. 待定

| 编号 | 问题 | 影响 |
|---|---|---|
| Q8 | 首批要支持哪些工具？（**已定：只提供基本工具**，读写文件、执行命令、搜索代码等最小集） | 工具注册表初始集 |
| — | 技能自带 `bundledTools` 的边界（技能能否带工具） | 上下文 ④ 的模型 |
| — | 工具检索（Gorilla 式）何时引入 | 工具发现的演进 |
| — | 插件 sidecar 的 OS 级沙箱 | `plugin_system` 的进程隔离 |
| — | 四维风险画像的判定规则与阈值 | `judge.policyEvaluator`（`#5`） |

## 10. 参考

- `agent-research/infra-tools/01-mcp.md`（仅作需求参考）、`17-paper-toolformer.md`、`16-paper-voyager.md`（技能库）
- `30-extension/plugin-system.md`、`30-extension/plugin-development.md`
- `agent-research/infra-tools/06-e2b.md`、`08-modal-docker-sandbox.md`（沙箱）
- `skills/` 参考库（技能的 `SKILL.md` 格式与「小而可组合」哲学）
