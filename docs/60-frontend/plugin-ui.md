# 插件 UI 与前端扩展

> 状态：✅ v1 · 最后更新：2026-12-13
> 上游：ADR-0006（UI 内嵌）、ADR-0007（受控渲染）、ADR-0020（插件包与 ABI）
> 关联：`30-extension/plugin-system.md` §8、`30-extension/plugin-development.md` §7

本文回答：**插件如何扩展界面，宿主如何保证主题、响应式、安全与性能一致。**

---

## 1. 贡献模型

前端从 `Bootstrap.pluginUi` 读取已启用插件的 UI 贡献，构造成一个纯投影 `PluginRegistry`：

```ts
type PluginRegistry = {
  fences: Map<string, RendererRef>;   // ```html -> inline-ui renderer
  rawHtml?: RendererRef;              // 顶层 HTML 块
  messageActions: ActionRef[];        // 消息下方按钮
  composerActions: ActionRef[];       // 输入框上方按钮
  panels: PanelRef[];                 // 插件页面
  statusItems: ActionRef[];           // 顶栏状态项
};
```

- 注册表只依赖 `Bootstrap.pluginUi`；启用/禁用插件后 `chat.refresh()` 重新拉取快照，贡献立即增删。
- 同名 fence：按插件 id 排序，先者生效。
- 插件详情页的 `ui` 视图与注册表同源，便于排查“声明了但没出现”。

---

## 2. 消息渲染

宿主把助手文本分为两类片段：

1. **Markdown**：由现有解析器渲染；
2. **插件片段**：被插件声明的 fenced-code tag（如 ```html），或顶层 HTML 块（若渲染器声明 `rawHtml`）。

流式文本使用增量切分器（`components/inlineUi.ts`）：

- 只扫描新增行；
- `fences` 来自注册表；未声明 tag 的 fence 保持为普通代码块；
- 片段携带 `fence`，渲染时查表；插件被禁用后同一段历史文本回落为原始代码块。

持久消息走 Markdown 解析器；`case "code"` / `case "html"` 同样查表。**没有启用任何渲染器时，历史内容仍然完整可读。**

### 2.1 声明式渲染（默认）

- 宿主在 **Shadow DOM** 中渲染允许列表 HTML；
- 插件 CSS 作为 `<style>` 注入同一个 Shadow Root，只作用于该块；
- 应用 CSS 变量（颜色、字号、间距、圆角、图表色板）穿透 Shadow 边界自动继承；
- 不执行插件 JS；状态、表达式、表单、发送/复制/打开链接由宿主实现；
- 需要插件被信任：它与宿主共享布局与样式作用域。

实现：`components/RichHtml.tsx` 是通用允许列表渲染器；`plugins/PluginBlock.tsx` 负责 Shadow Root 挂载与样式加载。Inline UI 只是它的一位使用者。

### 2.2 iframe 渲染（第三方自定义视觉）

- 插件提供自包含 HTML（`ui.html`），宿主写入 `srcdoc`；
- `sandbox="allow-scripts"`，**不加** `allow-same-origin`，并注入 CSP（无网络，图片仅 https/data，脚本仅内联）；
- 宿主只接受来自该 iframe `contentWindow` 的消息；
- 消息协议见 `plugin-development.md` §7.2；
- 高度由插件通过 `phi.resize` 上报，宿主限制在 40–4000 px；
- 主题变化（明暗、动效、输入精度、窗口形态）会重新下发快照。

---

## 3. 其他界面贡献

| 贡献 | 行为 | 安全 |
|---|---|---|
| `messageActions` | 消息下方按钮；把展开后的 prompt 写入草稿，不自动发送 | 纯文本；`{text}` 截断 4k |
| `composerActions` | 输入框上方按钮；向草稿追加文本 | 纯文本 |
| `panels` | 设置页中的插件页面；在隔离 iframe 中打开 | 与渲染器相同的沙箱 |
| `statusItems` | 聊天顶栏静态状态项；可跳转面板 | 纯文本 |
| `config` | 设置页按字段类型生成表单 | 值长度与类型校验；secret 字段用密码框 |

---

## 4. 插件管理体验

设置 → 扩展：

- **插件**：列表显示来源（内置/已安装）、版本、能力、状态与错误；启用/禁用即时生效；从文件夹安装；卸载仅限第三方；详情页展示申请权限、工具/技能/hooks、配置表单、信任开关与安装位置。
- **连接器**：按插件分组；显示授权方式、scope、连接实例（label、账号、状态）；支持添加连接、OAuth 打开授权页/粘贴回调、API key 表单、测试、断开。安装与授权是两个独立动作。

---

## 5. 生命周期与稳定性

- `AppShell` 的页面所有权不变；插件页面是普通 `Page`，由 `createPageScene` 创建。
- `PluginMessageBlock` 以 `stateKey` 保持声明式块状态；虚拟滚动重挂载不会重置。
- iframe 渲染器每个片段一个实例；插件禁用后组件卸载，历史文本回退为代码块。
- 渲染器加载失败显示本地错误提示，不影响其他消息。

---

## 6. 可访问性与主题

- 声明式渲染沿用宿主的语义与样式：标题、列表、表格、表单、`aria-label`、键盘操作。
- iframe 渲染器必须自带可访问名称；宿主设置 `title`。
- 主题、密度、动效通过 CSS 变量与 `data-*` 信号传递；减少动效时宿主不再播放入场动画。
- 插件颜色应使用宿主令牌（`var(--accent)`、`var(--chart-1)`…），不要硬编码明暗主题。

---

## 7. 性能

- 注册表是纯 Map 查找；切分器按新增行工作，流式路径与插件数量无关。
- 声明式块不引入额外 iframe；Shadow DOM 的样式隔离由浏览器完成。
- iframe 只在片段出现时创建；插件页面只在导航到它时加载。
- 禁用插件不会重新挂载聊天场景；只更新注册表与消息片段。

---

## 8. 后续

- 插件命令、键位、上下文菜单的宿主渲染（清单字段已预留）。
- 声明式渲染器的组件扩展（插件提供受限的组件描述，而非仅 CSS）。
- 插件页面与面板的宿主桥事件（当前支持 `send/openUrl/copy/toast/resize`）。
- 第三方插件主题包。
