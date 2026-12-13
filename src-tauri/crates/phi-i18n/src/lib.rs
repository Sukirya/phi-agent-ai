use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    ZhCn,
}

impl Lang {
    pub fn parse(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase().replace('_', "-");
        match normalized.as_str() {
            "en" | "en-us" | "en-gb" | "english" => Some(Lang::En),
            "zh" | "zh-cn" | "zh-hans" | "zh-sg" | "cn" | "chinese" => Some(Lang::ZhCn),
            _ => None,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::ZhCn => "zh-CN",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    CURRENT.store(
        match lang {
            Lang::En => 0,
            Lang::ZhCn => 1,
        },
        Ordering::Relaxed,
    );
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::ZhCn,
        _ => Lang::En,
    }
}

pub fn resolve(override_lang: Option<&str>, configured: Option<&str>) -> Lang {
    override_lang
        .and_then(Lang::parse)
        .or_else(|| env_lang("PHI_LANG"))
        .or_else(|| configured.and_then(Lang::parse))
        .or_else(|| env_lang("LC_ALL"))
        .or_else(|| env_lang("LC_MESSAGES"))
        .or_else(|| env_lang("LANG"))
        .unwrap_or(Lang::En)
}

fn env_lang(name: &str) -> Option<Lang> {
    std::env::var(name).ok().and_then(|value| {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        Lang::parse(value)
    })
}

pub fn t(msgid: &str) -> String {
    match current() {
        Lang::En => msgid.to_string(),
        Lang::ZhCn => zh(msgid).unwrap_or(msgid).to_string(),
    }
}

pub fn t_args(msgid: &str, args: &[(&str, String)]) -> String {
    let mut text = t(msgid);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

fn zh(msgid: &str) -> Option<&'static str> {
    Some(match msgid {
        "Agent tasks" => "代理任务",
        "Agent tasks are active. Tap to return to phi-agent." => {
            "代理任务正在进行，点击返回 phi-agent。"
        }
        "Stop tasks" => "停止任务",
        "Android background execution is unavailable: {error}" => "Android 后台执行不可用：{error}",

        "New session" => "新会话",
        "Unknown language {lang}; expected en or zh-CN" => "未知语言 {lang}；可选 en 或 zh-CN",
        "Unknown theme {theme}; expected system, light or dark" => {
            "未知主题 {theme}；可选 system、light 或 dark"
        }
        "Unknown send key {key}; expected enter or mod_enter" => {
            "未知发送键 {key}；可选 enter 或 mod_enter"
        }

        "Missing path argument" => "缺少 path 参数",
        "Failed to read file: {error}" => "读取文件失败：{error}",
        "Not a file: {path}" => "不是文件：{path}",

        "File not found: {path}" => "文件不存在：{path}",
        "This file is not a text artifact and cannot be previewed" => {
            "该文件不是文本文件，无法预览"
        }
        "This file type cannot be previewed; open its folder instead" => {
            "该文件类型不支持预览，请打开它所在的文件夹"
        }

        "The process restarted while an approval was pending; the action was not executed. Review it and send the request again." => {
            "进程重启前正在等待审批，动作尚未执行。请核对后重新发起。"
        }
        "The process restarted before the run finished; side effects are unknown. Inspect the workspace before retrying." => {
            "进程重启前运行未正常结束，副作用结果未知。请检查工作区后决定是否重试。"
        }
        "(content could not be parsed)" => "（内容无法解析）",
        "(content is not readable)" => "（内容不可读）",

        "Unknown protocol {protocol}; expected anthropic_messages, openai_chat or openai_responses" => {
            "未知协议 {protocol}；可选：anthropic_messages、openai_chat、openai_responses"
        }
        "Unknown auth mode {auth}; expected x_api_key, bearer or none" => {
            "未知认证方式 {auth}；可选：x_api_key、bearer、none"
        }
        "Environment variable {name} is not set" => "环境变量 {name} 未设置",
        "Environment variable {name} is empty" => "环境变量 {name} 为空",
        "API key is empty" => "API Key 为空",

        "Sandbox is not available" => "沙箱不可用",
        "Workspace is not available: {error}" => "工作区不可用：{error}",
        "Access outside the workspace is denied" => "拒绝访问工作区之外的路径",
        "Invalid path" => "路径非法",
        "Path is not available: {error}" => "路径不可用：{error}",
        "Failed to resolve path" => "路径解析失败",
        "Failed to start command: {error}" => "启动命令失败：{error}",
        "Failed to wait for command: {error}" => "等待命令失败：{error}",

        "Approval request does not exist or has expired" => "审批请求不存在或已过期",
        "Approval request has no waiting channel" => "审批请求没有等待通道",
        "Approver exited" => "审批者已退出",
        "Approval timed out; treated as rejected" => "审批超时，按拒绝处理",
        "Run was cancelled; approval is void" => "运行已取消，审批失效",

        "Full access mode is on; the approval prompt was skipped" => {
            "完全访问模式已开启，已跳过审批提示"
        }
        "Unknown approval mode {mode}; expected standard or full_access" => {
            "未知审批模式 {mode}；可选 standard、full_access"
        }
        "Read-only access inside the workspace" => "工作区内只读访问",
        "Workspace writes are reversible and backed up; no approval required" => {
            "工作区写入可回退且会备份旧内容，无需审批"
        }
        "Empty command" => "空命令",
        "Command matches a dangerous pattern; denied by default" => "命令命中危险模式，默认拒绝",
        "Read-only command inside the workspace; no approval required" => {
            "工作区内的只读命令，无需审批"
        }
        "Project verification command; no approval required" => "项目验证命令，无需审批",
        "Command is not on the safe whitelist; human approval is required" => {
            "命令不在安全白名单中，需要人工审批"
        }
        "No policy matches {tool}; denied by default" => "没有匹配 {tool} 的策略，默认拒绝",
        "Managing a background shell started by Bash does not touch the workspace" => {
            "管理由 Bash 启动的后台 shell 不会触碰工作区"
        }
        "Searching the tool catalog only returns tool schemas" => "搜索工具目录只会返回工具 schema",
        "Reading long-term memory does not touch the workspace" => "读取长期记忆不会触碰工作区",
        "Memory writes pass the admission barrier and can be forgotten later" => {
            "记忆写入会经过准入，之后可以遗忘"
        }

        "The candidate fact is empty or has no meaningful content" => "候选事实为空或没有实质内容",
        "The candidate fact is too long ({max} characters max)" => {
            "候选事实过长（最多 {max} 个字符）"
        }
        "This memory scope needs a project, agent or run context" => {
            "该记忆作用域需要项目、Agent 或运行上下文"
        }
        "The validity window is invalid" => "有效期区间无效",
        "The confidence must be a finite number between 0 and 1" => {
            "置信度必须是 0 到 1 之间的有限数字"
        }
        "The candidate looks like a secret; sensitive values are not stored as memories" => {
            "候选内容疑似密钥；敏感值不会写入记忆"
        }
        "An identical fact already exists" => "已存在相同的事实",
        "Unknown memory scope: {scope}" => "未知记忆作用域：{scope}",
        "Run-scoped memories are written by the agent inside a run" => {
            "运行作用域的记忆由 Agent 在运行中写入"
        }
        "Memory record not found" => "记忆记录不存在",
        "Memory record is already inactive" => "记忆记录已失效",
        "User requested deletion" => "用户请求删除",
        "Select which memories to forget" => "请选择要遗忘哪些记忆",
        "Memory is not available" => "记忆功能不可用",
        "Unknown memory subcommand: {command}" => "未知 memory 子命令：{command}",
        "Unknown memory scope {scope}; expected user, project, agent or run" => {
            "未知记忆作用域 {scope}；应为 user、project、agent 或 run"
        }
        "Unknown memory source {source}; expected user, system, tool, model or external" => {
            "未知记忆来源 {source}；应为 user、system、tool、model 或 external"
        }
        "Unknown memory state {state}; expected active, invalidated or superseded" => {
            "未知记忆状态 {state}；应为 active、invalidated 或 superseded"
        }
        "Unknown episode source {source}; expected user_input, tool_result, model_output or external" => {
            "未知原文来源 {source}；应为 user_input、tool_result、model_output 或 external"
        }
        "--limit is not a number: {value}" => "--limit 不是数字：{value}",
        "--offset is not a number: {value}" => "--offset 不是数字：{value}",
        "{flag} is not a number: {value}" => "{flag} 不是数字：{value}",
        "{flag} must be a finite number: {value}" => "{flag} 必须是有限数字：{value}",
        "Conflicting memory ids" => "记忆 id 冲突",
        "memory search requires a query" => "memory search 需要一个查询词",
        "memory add requires --fact TEXT" => "memory add 需要 --fact TEXT",
        "This memory command requires --reason TEXT" => "该 memory 命令需要 --reason TEXT",
        "Unknown memory list argument: {arg}" => "未知 memory list 参数：{arg}",
        "Unknown memory search argument: {arg}" => "未知 memory search 参数：{arg}",
        "Unknown memory add argument: {arg}" => "未知 memory add 参数：{arg}",
        "Unknown memory invalidate argument: {arg}" => "未知 memory invalidate 参数：{arg}",
        "Unknown memory correct argument: {arg}" => "未知 memory correct 参数：{arg}",
        "memory correct requires --fact TEXT" => "memory correct 需要 --fact TEXT",
        "Unknown memory supersede argument: {arg}" => "未知 memory supersede 参数：{arg}",
        "memory supersede requires --fact TEXT" => "memory supersede 需要 --fact TEXT",
        "memory supersede requires --scope" => "memory supersede 需要 --scope",
        "Unknown memory forget argument: {arg}" => "未知 memory forget 参数：{arg}",
        "Do not combine --all with other forget selectors" => {
            "不要将 --all 与其他遗忘选择器组合使用"
        }
        "memory forget requires --id, --scope, --project, --run or --all" => {
            "memory forget 需要 --id、--scope、--project、--run 或 --all"
        }

        "Unknown provider: {id}" => "未知 provider：{id}",
        "Unknown gateway {gateway}; expected main, image or decision" => {
            "未知网关 {gateway}；可选 main、image、decision"
        }
        "maxOutputTokens must be greater than 0" => "maxOutputTokens 必须大于 0",
        "temperature must be between 0 and 2" => "temperature 必须在 0 到 2 之间",
        "Provider name cannot be empty" => "provider 名称不能为空",
        "baseUrl cannot be empty" => "baseUrl 不能为空",
        "baseUrl must start with http:// or https://" => "baseUrl 必须以 http:// 或 https:// 开头",
        "This auth mode requires an API key (an env:NAME reference works)" => {
            "该认证方式需要 API Key（可用 env:NAME 引用）"
        }
        "No provider is available" => "没有可用的 provider",
        "Provider {name} is disabled" => "provider {name} 已禁用",
        "Provider {name} is missing baseUrl" => "provider {name} 缺少 baseUrl",
        "Provider {name} is missing model" => "provider {name} 缺少 model",
        "Provider {name} has no primary model yet" => "provider {name} 还没有主模型",
        "Model {model} is disabled in this provider" => "模型 {model} 在此 provider 中已禁用",
        "Provider {name} has no API key" => "provider {name} 未配置 API Key",
        "Provider {name}: {error}" => "provider {name}: {error}",
        "Failed to create config directory: {error}" => "创建配置目录失败：{error}",
        "Failed to replace provider config: {error}" => "替换 provider 配置失败：{error}",
        "Custom header name cannot be empty" => "自定义 header 名称不能为空",
        "Header {key} is managed by the gateway and cannot be overridden in custom headers" => {
            "header {key} 由网关管理，不能在自定义 headers 中覆盖"
        }
        "Header {key} contains an invalid newline" => "header {key} 含有非法换行",

        "Session store is not available (session.store slot is missing)" => {
            "会话存储不可用（session.store 缺失）"
        }
        "Session store is not available" => "会话存储不可用",
        "This session still has a running task: {run_id}" => "该会话仍有运行中的任务：{run_id}",
        "Workspace does not exist or is not a directory" => "工作区不存在或不是目录",
        "Stopped: the in-flight request was aborted." => "已停止：进行中的请求已中止。",
        "Stopped: model request was aborted; no tool side effects occurred." => {
            "已停止：模型请求已中止，未产生工具副作用。"
        }
        "Stopped: cancelled during retry backoff." => "已停止：重试等待期间取消。",
        "Model call returned no response" => "模型调用没有得到响应",
        "Failed to save assistant message: {error}" => "保存助手消息失败：{error}",
        "Failed to save tool results: {error}" => "保存工具结果失败：{error}",
        "Stopped: the command was terminated and may have produced partial side effects. Inspect and verify the workspace (no automatic retry)." => {
            "已停止：命令被终止，但可能已产生部分副作用。请检查工作区并核对（不会自动重试）。"
        }
        "Stopped: the in-flight tool call was aborted." => "已停止：进行中的工具调用已中止。",
        "The model response was truncated by the output token limit ({max_output_tokens} tokens) three times; the run stopped to avoid an endless loop." => {
            "模型响应连续三次因输出 token 上限（{max_output_tokens} tokens）被截断；为避免无限循环，运行已停止。"
        }
        "The model repeatedly sent tool arguments that were not valid JSON; the run stopped without executing them." => {
            "模型反复发送不是合法 JSON 的工具参数；运行已停止，这些工具均未执行。"
        }
        "Response was truncated before the tool call completed; the tool was not executed." => {
            "响应在工具调用完成前被截断；该工具未执行。"
        }
        "Policy component is unavailable; denied by default" => "策略组件不可用，按默认拒绝处理",
        "Approval component is unavailable; denied by default" => "审批组件不可用，按默认拒绝处理",
        "Irreversible: code execution and permissions" => "不可逆：代码执行与权限",
        "Reversible: data modification" => "可逆：数据修改",
        "Failed to create approval: {error}" => "创建审批失败：{error}",
        "Approval outcome: {status}" => "审批结果：{status}",
        "The action changed after approval; the approval is no longer valid" => {
            "动作在审批后发生变化，审批失效"
        }
        "Human approval granted" => "人工审批通过",
        "The command was terminated and we cannot confirm whether side effects occurred; the run is awaiting reconciliation and will not retry automatically." => {
            "命令被终止，无法确认是否已产生副作用；运行进入待核对，不会自动重试。"
        }

        "Failed to create data directory: {error}" => "创建数据目录失败：{error}",
        "Failed to import provider environment variables: {error}" => {
            "provider 环境变量导入失败：{error}"
        }
        "All required slots are available" => "所有必需槽位齐备",
        "Failed to create workspace: {error}" => "创建工作区失败：{error}",
        "Workspace must be a directory" => "工作区必须是目录",
        "Unknown session: {id}" => "未知会话：{id}",
        "The session has an active run; cancel it before deleting" => {
            "会话正在运行；请先取消再删除"
        }
        "Node is in {mode} mode: {reason}" => "节点处于 {mode} 模式：{reason}",
        "Message is empty" => "消息为空",
        "Unknown thinking effort {effort}; expected off, low, medium, high, xhigh or max" => {
            "未知思考强度 {effort}；可选 off、low、medium、high、xhigh 或 max"
        }
        "Set a workspace first" => "请先设置工作区",
        "Workspace does not exist; set it again" => "工作区不存在，请重新设置",
        "Approval does not exist or was already handled" => "审批不存在或已处理",
        "Cancelled by user" => "用户取消",
        "Model gateway is not available" => "模型网关不可用",

        "network: request failed: {error}" => "network: 请求失败：{error}",
        "network: failed to read response: {error}" => "network: 读取响应失败：{error}",
        "invalid_response: response is not valid JSON: {error}" => {
            "invalid_response: 响应不是合法 JSON：{error}"
        }
        "network: failed to read stream: {error}" => "network: 读取流失败：{error}",
        "network: failed to list models: {error}" => "network: 请求模型列表失败：{error}",
        "invalid_response: model list is not valid JSON: {error}" => {
            "invalid_response: 模型列表不是合法 JSON：{error}"
        }
        "No provider is configured; add a provider or set the environment variables" => {
            "未配置模型提供方；请添加 provider 或设置环境变量"
        }
        "Provider has no model configured" => "provider 未配置模型",
        "Provider has no API key configured" => "provider 未配置 API Key",
        "(model returned no content)" => "（模型没有返回内容）",
        "Model response is missing choices" => "模型响应缺少 choices",
        "Model response failed: {error}" => "模型响应失败：{error}",
        "network: stream ended before the model finished" => "网络：模型尚未结束，流就中断了",
        "SSE data is not valid JSON: {error}" => "SSE 数据不是合法 JSON：{error}",
        "SSE error: {message}" => "SSE 错误：{message}",

        "No provider is configured; add one in Settings" => "还没有配置模型供应商；请在设置中添加",

        "Message is empty (use --message or pipe text through stdin)" => {
            "消息为空（用 --message 或从 stdin 输入）"
        }
        "Approval failed: {error}" => "审批失败：{error}",
        "Failed to read stdin: {error}" => "读取 stdin 失败：{error}",
        "--data-dir requires a value" => "--data-dir 缺少值",
        "--workspace requires a value" => "--workspace 缺少值",
        "--lang requires a value" => "--lang 缺少值",
        "Unknown sessions subcommand: {command}" => "未知 sessions 子命令：{command}",
        "Unknown command: {command}" => "未知命令：{command}",
        "Unknown approval mode {mode}; expected deny, allow or prompt" => {
            "未知审批模式 {mode}；可选 deny、allow、prompt"
        }
        "Unknown run argument: {arg}" => "未知 run 参数：{arg}",
        "Unknown approve argument: {arg}" => "未知 approve 参数：{arg}",
        "approve requires --allow or --deny" => "approve 需要 --allow 或 --deny",
        "Missing id" => "缺少 id",
        "Unknown providers subcommand: {command}" => "未知 providers 子命令：{command}",
        "--model-map expects key=model: {pair}" => "--model-map 需要 key=model 形式：{pair}",
        "--max-output-tokens is not a number: {value}" => "--max-output-tokens 不是数字：{value}",
        "--temperature is not a number: {value}" => "--temperature 不是数字：{value}",
        "--sort-index is not a number: {value}" => "--sort-index 不是数字：{value}",
        "Unknown provider argument: {arg}" => "未知 provider 参数：{arg}",
        "update requires a provider id" => "update 需要 provider id",
        "Internal error: index out of bounds ({flag})" => "内部错误：索引越界（{flag}）",
        "{flag} requires a value" => "{flag} 缺少值",

        "The node is read-only" => "该节点为只读模式",
        "Another phi-agent process is using this data directory" => {
            "另一个 phi-agent 进程正在使用该数据目录"
        }
        "Failed to open data directory lock: {error}" => "打开数据目录锁失败：{error}",
        "Failed to lock data directory: {error}" => "锁定数据目录失败：{error}",
        "Failed to serialize settings: {error}" => "序列化设置失败：{error}",
        "Failed to save settings: {error}" => "保存设置失败：{error}",
        "Required services are missing: {slots}" => "缺少必需的服务：{slots}",
        "Runtime is not available" => "运行时不可用",
        "Approval component is unavailable" => "审批组件不可用",
        "Journal unavailable" => "事件日志不可用",
        "Session projection did not materialize" => "会话投影未生成",
        "Run interrupted before the tool result was recorded; the action may have executed. The run needs manual reconciliation and will not be retried automatically." => {
            "运行在记录工具结果之前中断；动作可能已经执行。该运行需要人工核对，不会自动重试。"
        }

        "Failed to record the step start: {error}" => "记录步骤开始失败：{error}",
        "Failed to record the model call: {error}" => "记录模型调用失败：{error}",
        "Failed to record the model response: {error}" => "记录模型响应失败：{error}",
        "Failed to record the model failure: {error}" => "记录模型失败失败：{error}",
        "Failed to record the step completion: {error}" => "记录步骤完成失败：{error}",

        "Unknown subagent model: {model}" => "未知子代理模型：{model}",
        "Subagent model {model} is more capable than the lead model" => {
            "子代理模型 {model} 强于主代理模型"
        }
        "Another agent holds the workspace write lease" => "另一个代理持有工作区写租约",
        "Another agent holds the workspace write lease ({agent}); the action was denied." => {
            "另一个代理持有工作区写租约（{agent}）；动作已被拒绝。"
        }
        "The process restarted while this agent was active; it was not resumed." => {
            "进程重启时该代理仍在活动；它没有被自动恢复。"
        }
        "Parent run not found: {run_id}" => "父运行不存在：{run_id}",
        "The parent run belongs to another session" => "父运行属于另一个会话",
        "The parent run is no longer active" => "父运行已不再活跃",
        "A subagent cannot delegate to another subagent" => "子代理不能再派发子代理",
        "A subagent run requires an agent id" => "子代理运行需要代理 id",
        "A subagent run requires a thread id" => "子代理运行需要线程 id",
        "Unknown subagent: {agent}" => "未知子代理：{agent}",
        "Subagent {agent} is already running" => "子代理 {agent} 已在运行",
        "The subagent failed: {error}" => "子代理失败：{error}",
        "The subagent was stopped: {reason}. {stop}" => "子代理已停止：{reason}。{stop}",
        "Agent coordination does not touch the workspace; each subagent action is still policy-checked" => {
            "代理协调不触碰工作区；每个子代理动作仍会经过策略检查"
        }
        "Unknown agents subcommand: {command}" => "未知 agents 子命令：{command}",
        "agents requires a subcommand: list <session-id> or show <agent-id>" => {
            "agents 需要子命令：list <session-id> 或 show <agent-id>"
        }

        "Image generation is disabled" => "生图已禁用",
        "Image generation is not configured" => "生图尚未配置",
        "Image prompt egress is not granted" => "未授予图片提示词外发授权",
        "Unsupported image format {format}; expected png, jpeg, webp, gif or svg" => {
            "不支持的图片格式 {format}；应为 png、jpeg、webp、gif 或 svg"
        }
        "Image prompt is empty" => "图片提示词为空",
        "Image prompt is too long (max 4000 characters)" => "图片提示词过长（最多 4000 字符）",
        "Image request failed: {error}" => "生图请求失败：{error}",
        "Image provider returned {status}: {body}" => "生图供应商返回 {status}：{body}",
        "Image provider returned invalid JSON: {error}" => "生图供应商返回了无效 JSON：{error}",
        "The image provider returned a remote URL; configure it to return base64 data instead" => {
            "生图供应商返回了远程 URL；请将其配置为返回 base64 数据"
        }
        "Image data is not valid base64: {error}" => "图片数据不是有效的 base64：{error}",
        "The image provider returned no images" => "生图供应商没有返回图片",
        "Failed to read the selected image: {error}" => "读取所选图片失败：{error}",
        "Unsupported image format; use PNG, JPEG, WebP or GIF" => {
            "不支持的图片格式；请使用 PNG、JPEG、WebP 或 GIF"
        }
        "Attachment exceeds 20 MB" => "附件超过 20 MB",
        "Failed to import attachment: {error}" => "导入附件失败：{error}",
        "Image attachments are not available" => "图片附件能力不可用",
        "Image is too large ({bytes} bytes; max {max})" => "图片过大（{bytes} 字节；上限 {max}）",
        "The image provider returned an unsupported file format" => {
            "生图供应商返回了不支持的文件格式"
        }
        "Image MIME mismatch: provider said {provider}, bytes look like {sniffed}" => {
            "图片 MIME 不一致：供应商标注 {provider}，字节内容像 {sniffed}"
        }
        "Image generation is not available" => "生图能力不可用",
        "Image asset not found: {id} ({error})" => "图片资产不存在：{id}（{error}）",
        "Image metadata is unreadable: {error}" => "图片元数据无法读取：{error}",
        "Invalid image asset id: {id}" => "无效的图片资产 id：{id}",
        "Failed to write image asset: {error}" => "写入图片资产失败：{error}",
        "Failed to write image metadata: {error}" => "写入图片元数据失败：{error}",
        "Failed to write image: {error}" => "写入图片失败：{error}",

        "The decision model is disabled" => "决策模型已禁用",
        "The decision model is not configured" => "决策模型尚未配置",
        "Decision state egress is not granted" => "未授予决策状态外发授权",
        "Decision thresholds must be between 0 and 1" => "决策阈值必须在 0 到 1 之间",
        "Decision probability is outside 0..1: {value}" => "决策概率超出 0..1：{value}",
        "The decision response is missing a noul probability" => "决策响应缺少 noul 概率",
        "The decision response is missing a choice" => "决策响应缺少 choice",
        "The decision model chose an unknown option: {choice}" => {
            "决策模型选择了未知选项：{choice}"
        }
        "The decision response is missing a score" => "决策响应缺少 score",
        "The decision response has no answers object" => "决策响应没有 answers 对象",
        "The decision response is missing answer {id}" => "决策响应缺少答案 {id}",
        "Decision request failed: {error}" => "决策请求失败：{error}",
        "Decision provider returned {status}: {body}" => "决策供应商返回 {status}：{body}",
        "Decision provider returned invalid JSON: {error}" => "决策供应商返回了无效 JSON：{error}",
        "The decision model is not available" => "决策模型不可用",
        "Auto-approved by the decision model (probability {probability}, threshold {threshold})" => {
            "由决策模型自动放行（概率 {probability}，阈值 {threshold}）"
        }

        "Web search is disabled" => "网页搜索已禁用",
        "Web search egress is not granted" => "未授予网页搜索外发授权",
        "Web fetch is disabled" => "网页抓取已禁用",
        "Web fetch egress is not granted" => "未授予网页抓取外发授权",
        "Unknown web search provider: {provider}" => "未知网页搜索后端：{provider}",
        "The SearXNG endpoint is required" => "必须提供 SearXNG 端点",
        "The search query is empty" => "搜索词为空",
        "The search query is too long (max 1000 characters)" => "搜索词过长（最多 1000 字符）",
        "The search provider returned an invalid response" => "搜索后端返回了无效响应",
        "The {provider} search request failed: {error}" => "{provider} 搜索请求失败：{error}",
        "The {provider} search request returned {status}: {body}" => {
            "{provider} 搜索请求返回 {status}：{body}"
        }
        "The {provider} search response is not valid JSON: {error}" => {
            "{provider} 搜索响应不是有效 JSON：{error}"
        }
        "Web search limit reached for this turn (max {max})" => {
            "本轮网页搜索次数已达上限（最多 {max} 次）"
        }
        "Web fetch limit reached for this turn (max {max})" => {
            "本轮网页抓取次数已达上限（最多 {max} 次）"
        }
        "The URL is empty" => "URL 为空",
        "Invalid URL: {error}" => "URL 无效：{error}",
        "Only http and https URLs can be fetched" => "只能抓取 http 或 https URL",
        "URLs with embedded credentials are not allowed" => "不允许在 URL 中内嵌凭据",
        "The URL has no host" => "URL 缺少主机名",
        "Private or local addresses are not allowed" => "不允许访问私网或本地地址",
        "The endpoint is empty" => "端点为空",
        "Invalid endpoint: {error}" => "端点无效：{error}",
        "The endpoint must use http or https" => "端点必须使用 http 或 https",
        "The endpoint has no host" => "端点缺少主机名",
        "Failed to initialize the web search client: {error}" => {
            "初始化网页搜索客户端失败：{error}"
        }
        "Failed to initialize the web fetch client: {error}" => "初始化网页抓取客户端失败：{error}",
        "Failed to fetch {url}: {error}" => "抓取 {url} 失败：{error}",
        "The page returned {status}: {body}" => "页面返回 {status}：{body}",
        "Failed to read the response: {error}" => "读取响应失败：{error}",
        "The response is too large (max {max} bytes)" => "响应过大（最多 {max} 字节）",
        "Failed to extract text from the PDF: {error}" => "从 PDF 提取文本失败：{error}",
        "Failed to extract the page: {error}" => "提取页面内容失败：{error}",
        "Unsupported content type: {content_type}" => "不支持的内容类型：{content_type}",
        "Missing required argument: query" => "缺少必需参数：query",
        "Missing required argument: url" => "缺少必需参数：url",
        "Web access is not available" => "网页访问能力不可用",
        "Web search is not available" => "网页搜索能力不可用",
        "Web fetch is not available" => "网页抓取能力不可用",
        "External web access; the web configuration and egress grant gate it" => {
            "外部网页访问；由网页配置与外发授权共同把关"
        }
        "web requires a subcommand: status, configure, search or fetch" => {
            "web 需要子命令：status、configure、search 或 fetch"
        }
        "Unknown web subcommand: {command}" => "未知 web 子命令：{command}",
        "web search requires a query" => "web search 需要搜索词",
        "web fetch requires a URL" => "web fetch 需要 URL",
        "Cancelled" => "已取消",

        "This auxiliary role is not configured" => "该辅助角色尚未配置",
        "Auxiliary egress is not granted for this role" => "未授予该辅助角色的外发授权",
        "Auxiliary role is not configured: {role}" => "辅助角色尚未配置：{role}",
        "Auxiliary egress is not granted for {role}" => "未授予 {role} 的外发授权",
        "Auxiliary call for {role} timed out" => "辅助调用 {role} 超时",
        "Unknown auxiliary role {role}; expected one of {roles}" => {
            "未知辅助角色 {role}；应为 {roles} 之一"
        }
        "Auxiliary model is empty" => "辅助模型为空",
        "Auxiliary models are not available" => "辅助模型不可用",
        "The memory maintenance role is not ready" => "记忆整理角色尚未就绪",
        "No active facts to maintain" => "没有需要整理的活跃事实",
        "Operation has no op field" => "操作缺少 op 字段",
        "Invalid merge operation" => "无效的 merge 操作",
        "Merge references an unknown or oversized fact" => "merge 引用了未知或过长的事实",
        "Supersede references an unknown fact" => "supersede 引用了未知事实",
        "Invalid supersede operation" => "无效的 supersede 操作",
        "Forget is never performed automatically" => "forget 永远不会自动执行",
        "Unknown maintenance operation: {op}" => "未知整理操作：{op}",
        "The memory maintenance model returned no JSON object" => "记忆整理模型没有返回 JSON 对象",
        "The memory maintenance model returned incomplete JSON" => {
            "记忆整理模型返回了不完整的 JSON"
        }
        "The memory maintenance response is not valid JSON: {error}" => {
            "记忆整理响应不是有效 JSON：{error}"
        }
        "The memory maintenance response has no operations array" => {
            "记忆整理响应没有 operations 数组"
        }
        "Memory store is not available" => "记忆存储不可用",
        "Session title is empty" => "会话标题为空",

        "The memory consolidation model returned no JSON object" => {
            "记忆巩固模型没有返回 JSON 对象"
        }
        "The memory consolidation model returned incomplete JSON" => {
            "记忆巩固模型返回了不完整的 JSON"
        }
        "The memory consolidation response is not valid JSON: {error}" => {
            "记忆巩固响应不是有效 JSON：{error}"
        }
        "A dream operation has no op field" => "梦整理操作缺少 op 字段",
        "A dream operation has an empty fact" => "梦整理操作的事实为空",
        "A dream operation fact is too long" => "梦整理操作的事实过长",
        "A dream merge references unknown ids" => "梦整理 merge 引用了未知 id",
        "A dream supersede references an unknown id" => "梦整理 supersede 引用了未知 id",
        "A dream correction references an unknown id" => "梦整理 correct 引用了未知 id",
        "A dream invalidation references an unknown id" => "梦整理 invalidate 引用了未知 id",
        "A distilled fact needs the user or project scope" => {
            "提炼出的事实只能使用 user 或 project 作用域"
        }
        "Unknown dream operation: {op}" => "未知梦整理操作：{op}",
        "The dream exceeded the operation limit" => "本次梦整理超过了操作数量上限",
        "The dream exceeded the distilled fact limit" => "本次梦整理超过了提炼事实数量上限",
        "A merge references a fact that was already consumed" => {
            "merge 引用了已被其他操作消费的事实"
        }
        "A supersede references a fact that was already consumed" => {
            "supersede 引用了已被其他操作消费的事实"
        }
        "An invalidation references a fact that was already consumed" => {
            "invalidate 引用了已被其他操作消费的事实"
        }
        "A supersede did not change the fact" => "supersede 没有改变事实内容",
        "Failed to create the dream store: {error}" => "无法创建梦整理存储：{error}",
        "Failed to write the dream store: {error}" => "无法写入梦整理存储：{error}",
        "Failed to write the dream pointer: {error}" => "无法写入梦整理指针：{error}",
        "A dream merge references an unknown fact" => "梦整理 merge 引用了未知事实",
        "A dream supersede references an unknown fact" => "梦整理 supersede 引用了未知事实",
        "A dream {op} matched an existing fact: {id}" => "梦整理 {op} 命中了已有事实：{id}",
        "Applied" => "已应用",
        "Memory was forgotten, but the dream store could not be removed: {error}" => {
            "记忆已遗忘，但梦整理存储无法删除：{error}"
        }
        "Failed to record the context compaction: {error}" => "无法记录上下文压缩：{error}",

        "image requires a subcommand: configure, show, generate, list or delete" => {
            "image 需要子命令：configure、show、generate、list 或 delete"
        }
        "Unknown image subcommand: {command}" => "未知 image 子命令：{command}",
        "decision requires a subcommand: configure, show or test" => {
            "decision 需要子命令：configure、show 或 test"
        }
        "Unknown decision subcommand: {command}" => "未知 decision 子命令：{command}",
        "roles requires a subcommand: list, set or clear" => "roles 需要子命令：list、set 或 clear",
        "roles set requires a role name" => "roles set 需要角色名",
        "Unknown roles subcommand: {command}" => "未知 roles 子命令：{command}",
        "--prompt is required" => "必须提供 --prompt",
        "--state is required" => "必须提供 --state",
        "Invalid number for {flag}: {value}" => "{flag} 的数字无效：{value}",
        "Unknown argument: {arg}" => "未知参数：{arg}",
        "Background task failed: {error}" => "后台任务失败：{error}",

        "Failed to read the key file {path}: {error}" => "无法读取密钥文件 {path}：{error}",
        "The key file {path} is not valid JSON: {error}" => {
            "密钥文件 {path} 不是有效的 JSON：{error}"
        }
        "Unsupported key file version {version} in {path}" => {
            "{path} 中的密钥文件版本 {version} 不受支持"
        }
        "The key file {path} has a public key that does not match its secret" => {
            "密钥文件 {path} 的公钥与私钥不匹配"
        }
        "The public key is not valid" => "公钥无效",
        "The signature is not valid" => "签名无效",
        "The value is not valid base64url: {error}" => "该值不是有效的 base64url：{error}",
        "Expected {expected} bytes, got {actual}" => "期望 {expected} 字节，实际为 {actual} 字节",
        "Failed to read random bytes: {error}" => "无法读取随机数：{error}",
        "Failed to restrict the key file {path}: {error}" => {
            "无法限制密钥文件 {path} 的权限：{error}"
        }
        "Failed to read the TLS certificate: {error}" => "无法读取 TLS 证书：{error}",
        "Failed to read the TLS key: {error}" => "无法读取 TLS 私钥：{error}",
        "The TLS certificate and key are out of sync; delete the attach TLS directory to regenerate both" => {
            "TLS 证书与私钥不一致；删除 attach 的 TLS 目录以重新生成两者"
        }
        "Failed to generate the TLS certificate: {error}" => "无法生成 TLS 证书：{error}",
        "The TLS certificate or key is not valid: {error}" => "TLS 证书或私钥无效：{error}",
        "The TLS fingerprint is not valid hex: {error}" => "TLS 指纹不是有效的十六进制：{error}",
        "The TLS fingerprint must be a SHA-256 digest (32 bytes)" => {
            "TLS 指纹必须是 SHA-256 摘要（32 字节）"
        }
        "This is not a connection link (expected the phi1. prefix)" => {
            "这不是连接链接（应以 phi1. 开头）"
        }
        "The connection link is damaged: {error}" => "连接链接已损坏：{error}",
        "This connection link uses version {version}; this build supports version {supported}" => {
            "该连接链接使用版本 {version}；此构建支持版本 {supported}"
        }
        "The connection link has no addresses" => "连接链接中没有地址",
        "The connection link has no pairing secret" => "连接链接中没有配对密钥",
        "The connection link has no fingerprint" => "连接链接中没有指纹",
        "Failed to read {path}: {error}" => "无法读取 {path}：{error}",
        "The attach state file {path} is damaged: {error}" => {
            "attach 状态文件 {path} 已损坏：{error}"
        }
        "The device store uses version {version}; this build supports version {supported}" => {
            "设备存储使用版本 {version}；此构建支持版本 {supported}"
        }
        "The pairing store uses version {version}; this build supports version {supported}" => {
            "配对存储使用版本 {version}；此构建支持版本 {supported}"
        }
        "The command log uses version {version}; this build supports version {supported}" => {
            "命令日志使用版本 {version}；此构建支持版本 {supported}"
        }
        "Pair new device" => "配对新设备",
        "No attach server is running for {path}; start `phi-headless serve` first" => {
            "{path} 没有运行 attach 服务端；请先启动 `phi-headless serve`"
        }
        "The attach handshake timed out" => "attach 握手超时",
        "TLS handshake failed: {error}" => "TLS 握手失败：{error}",
        "WebSocket upgrade failed: {error}" => "WebSocket 升级失败：{error}",
        "The connection closed before the handshake" => "连接在握手前已关闭",
        "The first frame must be a hello message" => "第一帧必须是 hello 消息",
        "The hello message is not valid: {error}" => "hello 消息无效：{error}",
        "This node speaks attach protocol {supported}; the client sent {requested}" => {
            "此节点使用 attach 协议 {supported}；客户端发送的是 {requested}"
        }
        "This device is not paired with the node; use a connection link" => {
            "此设备尚未与该节点配对；请使用连接链接"
        }
        "The connection link is invalid or expired" => "连接链接无效或已过期",
        "Device" => "设备",
        "This connection is already authenticated" => "此连接已完成认证",
        "The frame is not valid JSON: {error}" => "帧不是有效的 JSON：{error}",
        "Binary frames are not supported" => "不支持二进制帧",
        "This device is attached read-only" => "此设备以只读方式附加",
        "This command id belongs to another device" => "该命令 ID 属于另一台设备",
        "This command expired before it reached the node" => "该命令到达节点前已过期",
        "This command is handled by the attach server" => "该命令由 attach 服务端处理",
        "Failed to create the attach directory: {error}" => "无法创建 attach 目录：{error}",
        "Failed to listen on {addr}: {error}" => "无法监听 {addr}：{error}",
        "The attach server has no address to advertise" => "attach 服务端没有可公布的地址",
        "An advertised attach address is empty" => "公布的 attach 地址为空",
        "Attach addresses must use wss://: {value}" => "attach 地址必须使用 wss://：{value}",
        "Attach address has no host: {value}" => "attach 地址缺少主机名：{value}",
        "Failed to read the pairing request: {error}" => "无法读取配对请求：{error}",
        "The pairing request is damaged: {error}" => "配对请求已损坏：{error}",
        "Unsupported pairing request version" => "不支持的配对请求版本",
        "The pairing request has an invalid secret hash" => "配对请求的密钥哈希无效",
        "The pairing request has an invalid expiry" => "配对请求的过期时间无效",
        "The pairing request already expired" => "配对请求已过期",
        "The pairing request expiry is too far in the future" => "配对请求的过期时间过远",
        "Failed to read the paired server list: {error}" => "无法读取已配对服务器列表：{error}",
        "The paired server list is damaged: {error}" => "已配对服务器列表已损坏：{error}",
        "The paired server list uses version {version}; this build supports version {supported}" => {
            "已配对服务器列表使用版本 {version}；此构建支持版本 {supported}"
        }
        "No paired server is named {name}; run `attach servers` to list them" => {
            "没有名为 {name} 的已配对服务器；运行 `attach servers` 查看列表"
        }
        "No server is paired with this client; run `attach pair --link <link>` first" => {
            "此客户端尚未配对任何服务器；请先运行 `attach pair --link <链接>`"
        }
        "More than one server is paired; choose one with --server" => {
            "已配对多个服务器；请用 --server 指定"
        }
        "The node did not prove the identity in the connection link" => {
            "节点未能证明连接链接中的身份"
        }
        "The node answered with a different attach protocol" => "节点响应的 attach 协议不同",
        "The node answered with an unexpected frame" => "节点响应了意外的帧",
        "The connection timed out" => "连接超时",
        "The node speaks attach protocol {version}; this client speaks {supported}" => {
            "节点使用 attach 协议 {version}；此客户端使用 {supported}"
        }
        "The address answered as node {node}, expected {expected}" => {
            "该地址响应的节点是 {node}，期望 {expected}"
        }
        "The node closed the connection" => "节点关闭了连接",
        "The node sent a frame this client does not understand: {error}" => {
            "节点发送了此客户端无法理解的帧：{error}"
        }
        "The node did not answer in time" => "节点未及时响应",
        "The node did not answer the command in time" => "节点未及时响应命令",
        "The node returned an empty command result" => "节点返回了空的命令结果",
        "The command failed" => "命令失败",
        "The node did not prove the identity that was paired" => "节点未能证明已配对的旧身份",
        "The connection link has no reachable address" => "连接链接中没有可达的地址",
        "The paired server has no reachable address" => "已配对服务器没有可达的地址",
        "Failed to create the invite directory: {error}" => "无法创建邀请目录：{error}",
        "The node sent a damaged pairing acknowledgement" => "节点发送的配对确认已损坏",
        "The node rejected the pairing request" => "节点拒绝了配对请求",
        "The node did not answer the pairing request; start `phi-headless serve` first" => {
            "节点未响应配对请求；请先启动 `phi-headless serve`"
        }
        "The node speaks attach protocol {version}; this build speaks {supported}" => {
            "节点使用 attach 协议 {version}；此构建使用 {supported}"
        }
        "The node is bound to loopback; other devices cannot reach it. Start `serve --lan` to allow LAN attach." => {
            "节点仅绑定回环地址，其他设备无法连接。使用 `serve --lan` 允许局域网附加。"
        }
        "Connection link (single use):" => "连接链接（一次性）：",
        "Paired with {node} as {role}" => "已与 {node} 配对，角色 {role}",
        "Streaming events for session {id}; press Ctrl+C to stop" => {
            "正在接收会话 {id} 的事件；按 Ctrl+C 停止"
        }
        "The node answered with an unexpected result: {outcome}" => {
            "节点返回了意外的结果：{outcome}"
        }
        "This attach command does not need a connection" => "该 attach 命令无需建立连接",
        "Attach server for node {node} is listening" => "节点 {node} 的 attach 服务端正在监听",
        "Reachable from this machine and the local network" => "可从本机与局域网访问",
        "The node listens on loopback but the link advertises a network address; only a local proxy on that address will be reachable." => {
            "节点只监听回环地址，但链接公布了网络地址；只有该地址上的本地代理可达。"
        }
        "Reachable from this machine only; start with --lan to allow LAN attach" => {
            "仅可从本机访问；使用 --lan 启动以允许局域网附加"
        }
        "Create another link with `attach invite --data-dir <server data dir>`" => {
            "使用 `attach invite --data-dir <服务端数据目录>` 创建新的链接"
        }
        "Failed to listen for Ctrl+C: {error}" => "无法监听 Ctrl+C：{error}",
        "Stopping the attach server" => "正在停止 attach 服务端",
        "Invalid listen address {value}: {error}" => "监听地址无效 {value}：{error}",
        "Unknown pairing role {role}; expected control or view" => {
            "未知配对角色 {role}；可选 control 或 view"
        }
        "Invalid pairing TTL {value}: {error}" => "配对有效期无效 {value}：{error}",
        "Unexpected serve argument: {argument}" => "serve 参数意外：{argument}",
        "Missing attach subcommand (pair, servers, devices, sessions, …)" => {
            "缺少 attach 子命令（pair、servers、devices、sessions 等）"
        }
        "Missing connection link (--link)" => "缺少连接链接（--link）",
        "Unexpected argument: {argument}" => "参数意外：{argument}",
        "Missing {what}" => "缺少{what}",
        "Missing session id" => "缺少会话 ID",
        "Missing --message" => "必须提供 --message",
        "Missing approval id" => "缺少审批 ID",
        "Choose --allow or --deny" => "请选择 --allow 或 --deny",
        "Invalid cursor {value}: {error}" => "游标无效 {value}：{error}",
        "Unknown attach subcommand: {command}" => "未知 attach 子命令：{command}",

        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_aliases() {
        assert_eq!(Lang::parse("EN"), Some(Lang::En));
        assert_eq!(Lang::parse("zh_CN"), Some(Lang::ZhCn));
        assert_eq!(Lang::parse("zh-Hans"), Some(Lang::ZhCn));
        assert_eq!(Lang::parse("fr"), None);
    }

    #[test]
    fn core_messages_have_translations() {
        for msgid in [
            "New session",
            "Access outside the workspace is denied",
            "Message is empty",
            "The node is read-only",
            "Another phi-agent process is using this data directory",
            "Failed to record the step start: {error}",
            "Memory record not found",
            "The candidate looks like a secret; sensitive values are not stored as memories",
            "memory forget requires --id, --scope, --project, --run or --all",
            "Unknown thinking effort {effort}; expected off, low, medium, high, xhigh or max",
            "The model response was truncated by the output token limit ({max_output_tokens} tokens) three times; the run stopped to avoid an endless loop.",
            "The model repeatedly sent tool arguments that were not valid JSON; the run stopped without executing them.",
            "The connection link is invalid or expired",
            "This device is attached read-only",
            "This command expired before it reached the node",
            "The node is bound to loopback; other devices cannot reach it. Start `serve --lan` to allow LAN attach.",
        ] {
            assert!(zh(msgid).is_some(), "missing translation: {msgid}");
        }
    }
}
