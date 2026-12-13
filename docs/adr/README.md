# 架构决策记录（ADR）

> 状态：🌿 · 最后更新：2026-12-13

本目录存放 phi-agent 的架构决策记录。ADR 记录**难以逆转、且当时有真实取舍**的决定，让后来者知道「为什么是这样」。

---

## 什么时候写 ADR（三条门槛，缺一不写）

一个决定**同时**满足以下三条，才值得写 ADR：

1. **难逆**：改回去的成本很高（换语言、换同步模型、换插件 ABI）。
2. **反直觉**：没有上下文的人会问「为什么不那样做」。
3. **真有取舍**：当时确实有别的合理选项，且各有利弊。

三条缺一不写：

- 容易改的决定（选个配置项）：改了就是，不需要 ADR。
- 不反直觉的决定（显然这样做）：没人会问，不需要 ADR。
- 没有取舍的决定（只有一条路）：记录「我做了显然的事」没有价值。

> 门槛借鉴 `skills/docs/engineering/domain-modeling.md`。

---

## 格式

```
adr/
├── 0001-<slug>.md
├── 0002-<slug>.md
└── README.md   ← 本文件（含索引）
```

每份 ADR 一页以内，四段：

```markdown
# NNNN. <决定的一句话标题>

- 状态：提议 / 已接受 / 已废弃（被 NNNN 取代）
- 日期：YYYY-MM-DD
- 决策者：

## 背景
（什么问题逼出了这个决定？约束是什么？）

## 决定
（我们决定做什么。一句话说清。）

## 取舍
（选了 A，放弃了 B 和 C，各自代价是什么。为什么 A 的代价可接受。）

## 后果
（这个决定带来的影响、后续要注意的事、何时应该重新审视。）
```

---

## 索引

| 编号 | 标题 | 状态 | 日期 |
|---|---|---|---|
| [0001](0001-microkernel-and-plugins.md) | 采用「微内核 + 插件」架构 | 已接受 | 2026-11-08 |
| [0002](0002-event-sourcing-on-core-lines.md) | 会话/运行主线采用事件溯源 | 已接受 | 2026-11-08 |
| [0003](0003-rust-core-typescript-shell.md) | 共享内核采用 Rust，外壳采用 TypeScript | 部分被取代（0018） | 2026-11-08 |
| [0004](0004-peer-node-topology.md) | 协同拓扑采用「对等节点」 | 已接受 | 2026-11-08 |
| [0005](0005-plugin-abi-tiers.md) | 插件以 TypeScript 为主，性能敏感处自带原生 CLI | 已接受（修订） | 2026-11-08 |
| [0006](0006-plugin-ui-embedded.md) | 插件 UI 一律内嵌于外壳布局，不建独立窗口 | 已接受 | 2026-11-08 |
| [0007](0007-plugin-runtime-and-ui-isolation.md) | 插件运行与隔离：QuickJS 内核引擎 + UI 受控组件协议 | 已接受 | 2026-11-08 |
| [0008](0008-optional-task-entity.md) | 引入可选的「任务 Task」作为顶层目标（B-lite） | 已废弃（被 0012 取代；Task 已删除） | 2026-11-08 |
| [0009](0009-narrow-kernel-and-release-baseline.md) | 内核狭义化，能力由「发行基线 + 必需槽位」保证 | 已接受 | 2026-11-08 |
| [0010](0010-security-authority-and-approval-binding.md) | 安全权威只能收紧；审批绑定冻结后的具体动作 | 已接受 | 2026-11-08 |
| [0011](0011-handoff-unit-is-session.md) | 换端以整个 Session 为所有权单位 | 已接受 | 2026-11-08 |
| [0012](0012-matter-instead-of-task.md) | 用 Matter（事项）取代隐式 Task 作为长期目标 | 已接受 | 2026-11-22 |
| [0013](0013-thread-scoped-delegation.md) | 多 Agent 采用同会话消息线程与子 Run（Lead-Sidekick） | 已接受 | 2026-11-22 |
| [0014](0014-auxiliary-model-roles.md) | 辅助模型按角色绑定，作为服务调用而不是 Agent | 已接受 | 2026-11-22 |
| [0015](0015-decision-model-jev.md) | 决策模型作为有界判断层（Jev），而不是文本生成器 | 已接受 | 2026-11-22 |
| [0016](0016-image-generation-config.md) | 生图使用独立配置与端口，模型由用户选择 | 部分被取代（0017） | 2026-11-22 |
| [0017](0017-image-generation-gateway-binding.md) | 隔离的模型网关：main / image / decision | 已接受 | 2026-11-29 |
| [0018](0018-native-shell-ui.md) | 桌面与 Android 主界面采用 Native Shell（NSH） | 已接受 | 2026-12-13 |

## 候选（尚未落定）

| 候选 ADR | 依赖 | 说明 |
|---|---|---|
| 辅助模型审批的判定接口与默认规则 | Q9 | `judge.approver` 的接口与默认策略 |
| 插件分发与市场信任模型 | Q11 | `provider.pluginRegistry`、签名与来源验证 |
| [0020](0020-plugin-package-and-sidecar-abi.md) | 插件包 + sidecar JSONL ABI；取代 QuickJS 默认档与 MCP 接入 | 已接受 | 2026-12-13 |
| [0021](0021-connectors-authorization.md) | 连接器：安装与授权分离，多实例，API key/OAuth2/custom | 已接受 | 2026-12-13 |
