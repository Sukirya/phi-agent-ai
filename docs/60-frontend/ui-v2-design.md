# UI v2 设计方案（原型：`ui-lab/`）

> 状态：已接入主应用；本文保留 2026-12-04 原型设计，当前实现以 §10 为准（2026-12-06）。
> 性质：原型设计与演进记录。§9 是历史计划，不是当前待办。
> 取代：`form-factor-refactor-plan.md` 的「双壳、单核、三信号」目标架构（该文档的清理类 WP 仍可参考）。
> 范围：主应用采用独立 rya-ui 的新 0.1 API；原型阶段不依赖组件库的约束已被后续集成决定替代。
> 原型目录：本机为 `ui-v2/`（未纳入版本库）；下文 `ui-lab/` 均指同一原型。

---

## 0. 访谈结论（用户已拍板）

| 问题 | 决定 |
|---|---|
| 交付形式 | 独立 Solid 原型 `ui-lab/`：mock 数据、不连 Tauri、不依赖 rya-ui、纯 CSS + token；附架构与规范文档 |
| 配色 | 中性底 + 克制蓝：白/浅灰底，唯一强调色蓝 `#3B6CF6`，只用于选中、焦点、链接、主按钮 |
| 形状与密度 | **按输入方式自适应**：鼠标（fine）精致小圆角 36px 行高；触屏（coarse）胶囊/大圆角 46–54px 行高 |
| 动效 | 手势跟手 + 克制过渡：移动端抽屉/返回/底部弹层跟手，松手按速度落位；桌面 150–280ms 淡入+小位移，不弹跳 |
| 桌面设置 | 全窗口接管：侧栏从会话列表切换为设置导航（顶部 ← 返回），右侧居中内容列（≤680px） |
| 移动设置 | 分组卡片 + 下钻：浅灰底白色圆角分组卡，行=图标·标题·当前值·›；大标题滚动收进顶栏；下钻右侧推入、可右滑返回；单选项用底部弹层 |
| 桌面侧栏收起 | 展开 / 完全隐藏（顶栏只留「展开」「新建」） |
| 原型范围 | 聊天全状态、侧栏与会话操作、设置：通用 + 供应商、设置：模型角色 + 记忆（全部） |
| 字体 | 保留 Figtree Variable + Maple Mono；中文走系统 UI 字体 |
| 加分项 | 精致、协调、呼吸感（留白充足、疏密有节奏、视觉噪音低、不拥挤） |
| 已知偏好 | 用户本人开着「减少动态效果」：reduced 只去位移/缩放，**保留淡入淡出与状态反馈**；预览需要 Motion Auto/Full/Reduced 开关 |

参考：DeepSeek App 侧栏（推拉式抽屉：舞台右移、缩小、圆角、泛白；抽屉内搜索胶囊、分组标签、选中行淡蓝胶囊、底部头像行）。

---

## 1. 架构：一个路由模型 × 两种框架投影 × 四个正交信号

对 DeepSeek 方案（双壳/单核/三信号）的改进点：

1. **框架按空间选，不按平台选**。「桌面壳/移动壳」改为 `split` / `stack` 两种 *导航投影*，由应用可用宽度决定（`< 760px → stack`）。桌面窄窗口自动变抽屉+栈（触控板横扫也能开抽屉），安卓平板横屏自动变分栏。平台不再决定布局。
2. **平台只决定 chrome 与能力**：标题栏按钮（Windows/Linux caption、macOS 红绿灯）、系统返回、在文件夹中显示等，统一成 `capabilities`，页面里不出现 `isMobile`。
3. **导航是数据**：一个类型化 `Page[]` 栈，聊天是永久根。两个框架各自投影同一个栈：stack 投影成可横滑的全屏视图栈；split 投影成「设置接管侧栏+内容」「产物=右侧面板」。窗口拖宽拖窄时，同一状态无缝换投影。
4. **返回只有一条路径**：Esc、安卓手势、浏览器后退、顶栏返回按钮、横滑返回 → 全部进 `nav.back()`：先关最上层浮层（弹层/菜单/对话框/抽屉，LIFO），再按离开守卫弹出页面，都不消费则交给平台退出。
5. **手势交给浏览器物理**：抽屉、横滑返回、底部弹层拖拽关闭全部用原生 scroll-snap 实现（无 pointer 事件物理代码），天然有惯性、速度判定、可中断；视觉联动用 scroll-driven animation（不支持时 JS 写 `--p` 兜底）。
6. **自适应浮层**：同一个 `createOverlay()`，split 下渲染为锚定 popover（原生 `popover` + CSS anchor positioning），stack 下渲染为底部弹层（原生 `<dialog>` + scroll-snap）。模型选择、会话操作、单选设置全部复用。

### 1.1 四个信号（只有 `app/env.ts` 读设备）

| 信号 | 来源 | 写到 `<html>` | 决定什么 |
|---|---|---|---|
| frame | 应用宽度（ResizeObserver，阈值 760） | `data-frame="split|stack"` | 导航投影、页边距、分组表面样式、浮层形态 |
| input | `(pointer: coarse)`，可 `?input=` 覆盖 | `data-input="pointer|touch"` | 命中区、控件高度、圆角、字号、手势开关 |
| motion | `prefers-reduced-motion` + 偏好覆盖 | `data-motion="full|reduced"` | 位移/缩放 token 归零、平滑滚动开关 |
| theme | 偏好 system/light/dark | `data-theme`（system 时不写） | `light-dark()` 配色 |
| platform | 原生注入（原型：UA 或 `?platform=`） | `data-platform` | 只给 capabilities 用 |

组件内部布局再用 **容器查询**（composer 工具栏、审批卡按钮、供应商卡元信息），不看视口。

### 1.2 分层与目录（原型即目标结构）

```
ui-lab/
  index.html                 应用（真实视口，可在手机上直接打开）
  lab.html                   评审台：桌面 iframe + 手机 iframe + 主题/动效/语言/平台开关
  src/
    app/        env.ts（信号）· prefs.ts（偏好）· nav.ts（页面栈/返回/守卫/投影）· App.tsx
    frames/     SplitFrame.tsx · StackFrame.tsx（抽屉+视图栈）· Stack.tsx（scroll-snap 栈）· WindowChrome.tsx
    scenes/     chat/ · sessions/ · settings/   ← 只写一份，不知道自己在哪个 frame
    ui/         原语（新组件库将替换这一层）：Button/IconButton/Switch/TextField/Segmented/
                Sheet/Popover/Menu/Choice/List/Dialog/Toast/Spinner/icons
    styles/     tokens.css · base.css · ui.css · frames.css · chat.css · settings.css · lab.css
    mock/       data.ts（fixtures，形状贴近 src/generated）· chat.ts · settings.ts
    i18n/       index.ts（t/tArgs/locale）· zh.ts（唯一含中文的文件）
```

依赖方向：`scenes → ui → styles/tokens`；`frames → scenes`；`app` 被所有层读，但 `app` 不 import UI。scenes 只能问 `env.frame()`（导航形态）或 capability，不能问平台。

### 1.3 导航模型（`app/nav.ts`，已实现）

```ts
type Page =
  | { kind: "settings" }                          // 设置首页（stack=索引页；split=透明，显示首个分区）
  | { kind: "section"; section: "general" | "providers" | "roles" | "memory" }
  | { kind: "provider"; pool: "chat" | "image" | "decision"; providerId: string | null } // null=新建
  | { kind: "role"; role: "image" | "decision" | "titles" | "upkeep" | "summaries" }
  | { kind: "artifact"; artifactId: string };
```

- API：`pages / top / inSettings / push / back / settleAt(depth) / openSettings / closeSettings / showSection / openArtifact / closeArtifact / pushLayer(close) / guard(page, fn) / isGuarded / project({present, hidden})`。
- `project()`：当前框架安装投影。split 的 `hidden` 把 `{kind:"settings"}` 视为透明（back 会穿过它直接退出设置）；split 的 `present` 用 View Transition 做「进入/离开设置」「下钻/返回」动画，分区切换无动画（高频操作）。stack 不用 presenter，靠滚动。
- 守卫：脏草稿页面 `nav.guard(page, () => confirm…)`；横滑无法询问，所以被守卫页面锁定横滑，只留返回按钮。
- 系统返回：保留一个 history trap 条目，popstate → `back()`，消费了就重新压 trap。Tauri 安卓原生 back 事件直接调 `nav.back()`。

---

## 2. 视觉语言

### 2.1 颜色（`light-dark()` 成对）

| token | light | dark | 用途 |
|---|---|---|---|
| `--bg` | #FFFFFF | #18181B | 聊天画布 |
| `--bg-sidebar` | #F7F8FA | #141417 | 桌面侧栏 |
| `--bg-grouped` | #F3F4F6 | #111113 | 移动设置分组底 |
| `--surface` / `--surface-raised` | #FFF / #FFF | #1F1F23 / #26262B | 卡片、composer / 弹层 |
| `--fill` / `--fill-strong` | #F1F2F4 / #E8E9EC | #26262B / #303036 | 输入框、搜索胶囊、用户气泡 |
| `--fill-hover` / `--fill-press` | 黑 4.5% / 8.5% | 白 5% / 9% | 悬停 / 按压 |
| `--line` / `--line-strong` | #ECECEF / #DCDDE2 | #2A2A30 / #3A3A42 | 发丝线 |
| `--text` `-2` `-3` `-4` | #18181B #52525B #71717A #A1A1AA | #EDEDF0 #B6B6BE #8E8E98 #62626B | 正文/次要/辅助/占位 |
| `--accent` | #3B6CF6 | #5B8CFF | 主按钮、发送、开关 |
| `--accent-text` | #2D5BE3 | #93B2FF | 选中文字（淡蓝底上 ≥4.5:1） |
| `--accent-tint` | #EEF3FF | 蓝 14% | 选中行底 |
| danger / warning / success | #E5484D / #F59E0B / #1F9D63（各有 -text、-tint） | 提亮版 | 状态 |
| `--stage-veil` | 白 62% | 黑 42% | 抽屉打开时舞台泛白/压暗 |

规则：蓝色只出现在「当前选中、焦点环、链接、主操作、进行中」；其余一律中性灰。状态色只上图标与小标签，不铺大面积。

### 2.2 字体与字号

- `--font-sans`: Figtree Variable → PingFang SC / Microsoft YaHei UI / Noto Sans SC → system-ui
- `--font-mono`: Maple Mono → Cascadia Code / SF Mono
- 字号：12 / 13 / 14 / 16 / 18 / 22 / 28；字重 400 / 520 / 620
- 行高：UI 1.45；正文 prose 1.75（呼吸感核心）；标题 1.3
- 聊天正文：split 15px，stack 16px；UI 文字：pointer 14px，touch 16px

### 2.3 间距、圆角、密度

4px 网格：4 8 12 16 20 24 32 40 48 64。

| token | pointer | touch |
|---|---|---|
| `--hit` | 32 | 44 |
| `--control-h` | 34 | 44 |
| `--row-h`（侧栏会话行） | 34 | 46 |
| `--list-row-h`（设置行） | 48 | 54 |
| `--icon` | 18 | 22 |
| `--r-sm / md / lg / xl` | 8 / 10 / 14 / 18 | 12 / 14 / 18 / 24 |
| `--r-row`（会话行） | 8 | 16（近胶囊） |
| `--r-composer` | 20 | 26 |

| token | split | stack |
|---|---|---|
| `--gutter` | 24 | 16 |
| `--chat-max` | 740 | 100% |
| `--page-max`（设置内容列） | 680 | 100% |
| `--sidebar-w` | 268 | 抽屉 `min(84vw, 340px)` |

### 2.4 阴影

发丝线 + 柔和环境阴影：`--shadow-md`（弹层、composer）、`--shadow-lg`（对话框、菜单）、`--shadow-stage`（抽屉打开时舞台左侧投影）。暗色下阴影更深，并用 1px 白 6% 描边代替亮色下的灰边。

---

## 3. 布局规格

### 3.1 Split（桌面/宽屏）

```
┌──────────────┬────────────────────────────────────────────┐
│ φ Phi    [⊟] │ 会话标题 · 运行中◌                 [⋯] [─□×] │ ← 44px 顶栏（可拖拽区，caption 仅 Win/Linux）
│ [✎ 新会话 ⌘N]│                                            │
│ [⌕ 搜索    ] │        ┌──────────── 740 ────────────┐      │
│              │        │ 用户气泡（右，fill 底）         │      │
│ 今天          │        │ ◇ 思考 6 秒 · 读取文件 ×3   ›  │      │
│ ▌当前会话  ⋯ │        │ 助手正文（无气泡，1.75 行高）   │      │
│  另一个会话 ◌ │        │ ┌ 审批卡 ───────────────┐    │      │
│ 昨天          │        │ └──────────────────────┘    │      │
│  …           │        └──────────────────────────────┘      │
│              │        ╭──────── composer ─────────╮          │
│ ⚙ 设置        │        │ 描述一个任务…               │          │
└──────────────┘        │ [+] [Sonnet 5.5·高 ▾]   ◔ (↑)│          │
                        ╰────────────────────────────╯          │
```

- 侧栏 268px，`--bg-sidebar`；收起=完全隐藏（`grid-template-columns` 过渡），顶栏左侧出现「展开」「新建」。
- macOS：侧栏头部左侧留 78px 给红绿灯；Windows/Linux：顶栏最右 caption 按钮 46×44。
- 会话行：34px，r8；悬停 fill-hover，显示 ⋯；选中 accent-tint + accent-text 520；状态：运行=12px 旋转环，待审批=琥珀点，失败=红点，其余无标记（降噪）。
- 分组：今天 / 昨天 / 7 天内 / 30 天内 / 更早；组标签 12px text-3，上间距 20。
- 顶栏发丝线仅在 transcript 滚动后出现。
- 产物面板：右侧 `min(46%, 640px)` 并排，打开/关闭时宽度与聊天区一起平滑过渡；容器 < 700px 时改为覆盖式（带阴影、滑入滑出）。

### 3.2 Stack（手机/窄窗）

```
抽屉打开（推拉式，参考 DeepSeek）            抽屉关闭
┌───────────────────────┬────┐        ┌─────────────────────────┐
│ (⌕ 搜索对话…        )  │ ▓▓ │        │ [═]   会话标题      [✎] │
│                        │ ▓▓ │        │                         │
│ 今天                   │ 舞 │        │   …transcript…          │
│ ( 当前会话标题…   ⋯ )  │ 台 │        │                         │
│   另一个会话      ◌    │ 缩 │        │ ╭─────────────────────╮ │
│ 昨天                   │ 小 │        │ │ 描述一个任务…         │ │
│   …                    │ 圆 │        │ │ [+][模型▾]      ◔ (↑)│ │
│                        │ 角 │        │ ╰─────────────────────╯ │
│ (φ) Phi Agent      ⚙   │ ▓▓ │        └─────────────────────────┘
└───────────────────────┴────┘
```

- 抽屉宽 `min(84vw, 340px)`，露出约 16% 舞台；舞台随拖动：`scale 1→0.94`、圆角 `0→24px`、泛白 veil `0→0.62`、左侧投影；抽屉内容轻微视差（-24px→0）。
- 菜单图标用「两条线、下短上长」自绘（DeepSeek 式），比汉堡三线更轻。
- 抽屉：搜索胶囊 44px（fill 底，r-full）、组标签、会话行 46px r16（选中淡蓝胶囊 + ⋯）、底部身份行（φ 头像 + Phi Agent + ⚙），整行点进设置。
- 舞台顶栏：safe-area-top；左 [═]，中会话标题（16px 600，单行），右 [✎ 新会话]。
- composer 贴底，`safe-area-bottom`；`interactive-widget=resizes-content` 让键盘弹起时布局收缩。
- 会话操作：长按行或点 ⋯ → 底部操作弹层（重命名、删除）；重命名在弹层内输入。

### 3.3 设置

**IA 重构（8 个分区 → 4 个）**：

| 分区 | 内容 |
|---|---|
| 通用 General | 外观（跟随系统/浅色/深色）、语言、发送方式（Enter / Ctrl+Enter；**触屏下隐藏**，触屏 Enter 永不发送）、工作区（路径+选择文件夹）、关于（版本、节点、数据目录、打开数据目录[能力位]） |
| 模型供应商 Providers | 顶部分段控件切换三个池：对话 / 图像 / 决策（原 3 个 gateway 页合一）；供应商卡片列表 → 编辑页（连接、模型、高级、删除） |
| 模型角色 Model roles | 原「图像生成」「决策模型」「辅助模型×3」合并：每个角色一行（图标、名称、状态标签、当前模型），点进角色详情（启用、供应商、模型、参数、允许外发） |
| 记忆 Memory | 统计、搜索、添加、列表（范围/来源/置信度/时间徽标，二次确认删除） |

**Split 投影**：侧栏头部「← 设置」，下面分组导航（偏好：通用；模型：供应商、模型角色；数据：记忆），选中项 accent-tint。内容列居中 680，页标题 22px 620 + 描述 text-3；分组卡片 = 白底 + 1px line 描边 + r14，行间发丝线，行内控件（Select 弹出 popover、Switch、TextField）。下钻（供应商编辑、角色详情）在内容列内替换，带面包屑「模型供应商 › Anthropic」。

**Stack 投影**：
- 索引页（不是「通用」页）：大标题「设置」28px，滚动收进顶栏小标题（IntersectionObserver 切换）。
- 分组卡（`--bg-grouped` 底 + 白卡无边框 + r18）：
  - 偏好：外观 ›（弹层）、语言 ›（弹层）、发送方式 ›（仅鼠标设备）、工作区 ›（弹层内输入）
  - 模型：模型供应商「3 个」›、模型角色「3/5 就绪」›
  - 数据：记忆「128 条」›
  - 关于：版本 0.2.0
- 下钻页：顶栏 [‹ 设置] + 标题；横滑返回；被守卫时锁定横滑。

**同一组行原语**（两种投影共用，外观由 frame token 决定）：`ListGroup`、`NavRow`（›）、`ChoiceRow`（split=select popover，stack=值+›→弹层）、`SwitchRow`、`FieldRow`。

---

## 4. 聊天内容规格

| 行类型 | 设计 |
|---|---|
| 用户消息 | 右对齐气泡，fill 底，r18（touch r20），内边距 10×16，最大宽 80%；悬停显示时间 |
| 助手正文 | 无气泡、无头像，prose 1.75；段距 12；标题 16/600；列表缩进 20；行内代码 fill 底 r4；代码块 surface + line 描边 r12，头部语言名 + 复制，横向滚动 `overscroll-behavior-x: contain`（防止误开抽屉）；表格发丝线；引用左 2px line |
| 活动组 | 一行摘要：图标 + 「思考 6 秒 · 搜索 1 · 读取文件 ×3」+ ›，text-3 13.5px；运行中摘要与步骤图标为三点波纹；展开/收起为高度过渡；展开后是细竖线时间轴：步骤图标、动词、mono 目标、右侧耗时；运行中步骤文字 shimmer；失败步骤红色并自动展开 |
| 思考 | 活动组的第一步；展开显示思考原文（text-3，左侧竖线） |
| 审批卡 | 低风险=安静单行 + 内联按钮；中=line 描边卡 r16：盾牌图标 + 「运行命令？」+ 风险标签 + 倒计时（tabular）；命令块 mono fill 底；按钮右对齐「拒绝」「批准」；高=红色描边 + 「批准并运行」+ 说明。处理后收起为一行结果 |
| 产物卡 | r14 描边，40px 图标砖 + 标题 + 「Markdown · 4.2 KB」+「打开」；点开 → split 右面板 / stack 推入视图 |
| 运行提示 | 失败/中止：小色点 + 状态 + 首行错误 + 「详情」折叠 |
| 上下文压缩 | 居中细分隔线：「上下文已压缩 · 84.2k → 12.6k」 |
| 等待模型 | 运行中且无文本、无执行中的工具、无待审批时，末尾一行三点波纹（reduced：仅透明度波动） |
| 流式回复 | 无尾随光标点；整行淡入，已完成 Markdown 块柔和落定，增长中的最后一块呼吸（仅透明度，reduced 保留） |
| 空会话 | 居中问候「今天想做点什么？」+ 两个示例提示卡；split 下 composer 跟随居中，stack 下 composer 仍贴底 |
| 回到底部 | 上滑后出现的圆形按钮（fade + scale） |

Composer：r20/26，surface + `--shadow-md`；textarea `field-sizing: content`（JS 兜底），最多 8 行；工具行：[+ 附件]、[模型 · 思考强度 ▾]、右侧上下文环（20px，>80% 琥珀，>95% 红）、发送圆钮（蓝；空时 fill 灰；运行中变为中性色「■ 停止」，图标交叉淡化）。模型菜单：按供应商分组的模型列表（名称 + 上下文窗口）+ 底部 `‹ 高 ›` 式思考强度步进器（左右箭头逐档调整，端点禁用）。上下文环点开：用量、分段条（消息/工具/系统/剩余）、会话统计。

---

## 5. 动效规格（motion contract）

全局 token：`--ease-out cubic-bezier(.16,1,.3,1)`（进入）、`--ease-in cubic-bezier(.4,0,1,1)`（退出）、`--ease-move cubic-bezier(.2,0,0,1)`（移动）；时长 press 90 / hover 140 / enter 220 / exit 140 / panel 280ms。reduced 时 `--travel-*` 归零、`--pop-scale`/`--press-scale` 归 1，**淡入淡出保留**。

| 交互 | 触发 | 实现 | full | reduced | 中断 |
|---|---|---|---|---|---|
| 推拉抽屉 | 横滑舞台任意处 / 点 [═] / 点舞台露出部分 / back | 横向 scroll-snap（[抽屉][舞台]），scroll-timeline 驱动舞台 scale/圆角/veil/阴影、抽屉视差；IO 判定开合 | 跟手；程序触发用原生平滑滚动 | 跟手保留（直接操作）；无缩放无视差；程序触发瞬时，veil 淡化保留 | 原生可中断 |
| 设置/产物下钻（stack） | 点行 / back / 右滑 | 横向 scroll-snap 视图栈，被覆盖视图 view-timeline 视差 30% + 压暗，新视图左缘阴影 | 跟手 + 平滑 | 瞬时切换 + 新视图 160ms 淡入 | 原生可中断；settle 后同步 nav |
| 底部弹层 | 打开 / 下拉 / 点遮罩 / back | `<dialog>` 内纵向 scroll-snap（[空白][面板]），scroll-timeline 驱动遮罩；IO 判定关闭后 `close()` | 跟手 + 平滑 | 不滑动，面板与遮罩 160ms 淡入淡出 | 可中断 |
| 进入/离开设置（split） | 点设置 / ← / Esc | View Transition：侧栏面板旧左移淡出、新右入；内容面板淡入 + 上浮 8px | 240ms | 仅交叉淡化 | 动画期间新导航会跳过旧过渡 |
| 分区切换（split） | 点导航项 | View Transition 只动内容面板：旧淡出、新上浮 8px | 200ms | 仅淡化 | 快速连点会跳过旧过渡 |
| 产物面板（split） | 打开 / 关闭 | 并排：宽度与聊天区一起过渡 + 淡入滑入；覆盖：滑入滑出 | 220ms / 140ms 退出 | 无宽度动画，仅淡化 | 重新打开可打断 |
| 下钻（split 内容列） | 供应商编辑 / 角色详情 | View Transition 只动内容面板：12px 横移 + 淡化 | 220ms | 淡化 | — |
| 侧栏收起（split） | [⊟] / ⌘B | `grid-template-columns` 过渡，内容淡出 | 280ms move | 无宽度动画，仅内容淡化 | 可逆 |
| Popover / 菜单 | 点触发器 | 原生 popover + `@starting-style`，从触发器一角缩放 0.96→1 + 淡入；退出 120ms | 180ms | 仅淡入淡出 | — |
| 对话框 | 删除确认等 | `<dialog>` + `@starting-style`，scale 0.96 + 淡入；遮罩淡入 | 220ms | 仅淡入 | — |
| 新消息 | 发送 | 用户气泡 上浮 8px + 淡入；只在消息首次出现时播放，虚拟列表重新挂载不重播 | 220ms | 淡入 | — |
| 活动展开 | 点摘要 / 点步骤 | 分组与单个步骤都用 `<details>` + `::details-content` + `interpolate-size` 高度过渡；首次展开后内容保持挂载，收起也有动画 | 220ms | 仅淡入 | — |
| 运行中文字 | 步骤 running | 渐变 shimmer | 1.6s 循环 | 透明度呼吸 | — |
| 发送↔停止 | 运行状态 | 图标交叉淡化 + 0.8→1 | 160ms | 淡化 | — |
| 按压 | 按钮/行 | 背景即时加深；按钮 `scale .97` | 90ms | 无缩放 | — |

原则：状态、焦点、请求永不等待动画；打字、筛选 0ms；分区切换只做一次短促的交叉淡化；手势跟手、松手后才 settle。

---

## 6. 可访问性与平台细节

- 命中区 ≥ `--hit`（touch 44）；小图标用伪元素扩展命中区。
- 焦点环 2px `--focus-ring`，offset 2；弹层内高亮行即焦点指示，不画环。
- 抽屉打开时舞台 `inert`，关闭时抽屉 `inert`；视图栈非当前视图 `inert`；对话框用原生 modal。
- 横向代码块/表格 `overscroll-behavior-x: contain`，避免误触抽屉。
- 文本：`text-wrap: balance`（标题）、`pretty`（段落）；`overflow-wrap: anywhere` 只用于代码与链接。
- Safe area：顶栏 `--safe-top`，composer/弹层 `--safe-bottom`。
- 文档不滚动（`html { overflow: hidden }`），所有滚动面自管，避免安卓地址栏/回弹问题。

---

## 7. 评审台（lab.html）

- 左：桌面 iframe（1280×800 等比缩放）；右：手机 iframe（390×844，`?input=touch`）。
- 工具条：主题（系统/浅/深）、动效（Auto/Full/Reduced）、语言（中文/English）、平台（Web/Windows/macOS/Android）。偏好写 localStorage，iframe 通过 `storage` 事件实时同步；平台/输入走 URL 参数。
- 手机真机：`bun run ui-lab -- --host` 后用局域网地址打开 `/`。

---

## 8. 移植给新组件库的边界

- `styles/tokens.css` 是规范源：组件库直接采用四轴 token（color/density/space/motion）。
- `ui/` 原语只是视觉样板：组件库按同名替换，保持 DOM 契约（`data-*` 状态、`createOverlay` 的 popover↔sheet 自适应、`Sheet` 的 scroll-snap 结构）。
- `frames/` 与 `app/` 属于应用，不进组件库。
- `mock/` 换成真实 ChatProvider / bridge；scenes 只依赖 mock 模块导出的函数签名。

---

## 9. 原型阶段的历史进度（2026-12-04）

已完成（2026-12-04）：

- [x] 访谈与方案（本文）
- [x] `ui-lab/vite.config.ts`、`tsconfig.json`、`index.html`、`lab.html`、`src/vite-env.d.ts`
- [x] `src/styles/tokens.css`（四轴 token 全量）、`src/styles/base.css`
- [x] `src/app/prefs.ts`、`src/app/env.ts`、`src/app/nav.ts`
- [x] `src/i18n/index.ts`（`zh.ts` 待最后按 `t("…")` 扫描生成）
- [x] `src/mock/data.ts`（会话、完整 transcript、供应商、角色、记忆、上下文、流式脚本）、`src/mock/chat.ts`（会话增删改、发送→思考→工具→流式、停止、审批）

待做（按顺序）：

1. `src/ui/`：icons（lucide-solid 1.73 + 自绘菜单两线图标、φ 标）、Button/IconButton、Switch、TextField、Segmented、Spinner、`overlay.ts`（createOverlay）、Popover、Sheet（scroll-snap dialog）、Menu、Choice、List（ListGroup/NavRow/ChoiceRow/SwitchRow/FieldRow）、Dialog（confirm）、Toast；`styles/ui.css`
2. `src/frames/`：Stack.tsx（scroll-snap 视图栈 + IO settle + inert + 视差）、StackFrame.tsx（推拉抽屉 + 舞台 + 视图栈）、SplitFrame.tsx（侧栏/设置接管/产物面板/View Transition 投影）、WindowChrome.tsx；`styles/frames.css`
3. `src/scenes/sessions/`：SessionList（分组、搜索、行状态、⋯ 菜单/长按弹层、内联重命名）
4. `src/scenes/chat/`：ChatScene、ChatTopBar、Transcript（行渲染 + 贴底 + 回到底部）、Prose、ActivityGroup、ApprovalCard、ArtifactCard、ArtifactView、Notice、EmptyChat、Composer、ModelMenu、ContextMeter；`styles/chat.css`
5. `src/mock/settings.ts` + `src/scenes/settings/`：registry、SettingsNav（split）、SettingsIndex（stack，大标题收起）、SettingsPage 布局、GeneralSection、ProvidersSection（池分段）、ProviderEditor（守卫示例）、RolesSection、RoleDetail、MemorySection；`styles/settings.css`
6. `src/app/App.tsx` + `src/main.tsx`（按 frame 挂载 SplitFrame/StackFrame，快捷键 ⌘N/⌘,/⌘K/⌘B）
7. `src/lab/main.tsx` + `Lab.tsx` + `styles/lab.css`
8. `src/i18n/zh.ts`：扫描所有 `t("…")`/`tArgs("…")` 生成，保证零缺失
9. 根 `package.json` 增加 `ui-lab` / `ui-lab:build` 脚本；`eslint.config.js` files 增加 `ui-lab/src/**`
10. 验证：`tsc -p ui-lab`、`vite build`、headless Edge 截图（1440×900、390×844，明/暗，DPR 1/1.25/2）并按「先测量再改 CSS」修正

## 10. 主应用当前边界（2026-12-06）

- `src/app/App.tsx` 持有聊天实例与每个不可变 `Page` 的场景，`PageScene.tsx` 统一分派；frame 接收已创建的内容。跨 760px 断点保留输入 DOM、草稿与离开守卫。退出动画仅临时保留退出页 DOM。
- 设置首页与通用页复用 `GeneralSection`；删除重复 `SettingsIndex`。供应商、角色列表在返回前台时重新读取；`createEditorDraft` / `useEditGuard` 管理编辑基线与离开保护。手势不能跨过任何未保存页面。
- 平台窗口控制独立于布局：桌面窄窗也提供标题栏与窗口按钮。聊天资源失败、图片失败、产物失败、设置读取失败各自提供局部错误与重试。
- 聊天草稿按会话保存；异步发送和附件导入只修改原会话。主运行明确属于 `main` 线程；流式消息按模型调用及持久消息 ID 交接，删除正文相似性去重与旧风险文本推断。
- 虚拟聊天仅保留可见行及焦点邻域；Markdown 保留完成块身份；折叠活动延迟构造。内联 HTML 上限在解析前执行，图表限制 8 个系列、400 个总点。图片临近视口才读取，缓存有固定容量。会话与记忆列表每次展示 50 条，可继续展开。
- `@rya-ui/styles@0.2.0`、`@rya-ui/solid@0.2.0` 从 npm 获取，独立源码仓库为 `Sukirya/rya-ui`；本地嵌套 checkout 不属于主应用安装链。
- 完整处置、验证与未验证边界见 [前端清理记录](../70-quality/frontend-cleanup-2026-12-06.md)。原生手势、图片保存及 WebView 性能没有在本轮实机验证。
