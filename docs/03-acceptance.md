# 03 · 验收案例

2026-12-31 · `0.3.8` Windows x86_64 MSVC：CTX-01 续批（模型摘要刷新与 `/context` 可见性）验收。`model_summary_is_used_only_when_compact_and_it_fits` 增加 `Selection.model` 与 `preview.summary` 断言（模型摘要分支 true、auto 模式 false），`oversized_model_summary_falls_back_to_local_template` 增加 `!selected.model` 断言；`stats` 构造补充 `summary: false`；既有 0.3.7 摘要/合并/回退测试保持通过。Python 回环新增 2 项：`test_compact_model_refresh_regenerates_summary` 验证三问 → `/compact model` 首次摘要（`Model summary ready: 1 older pairs summarized`）→ `/compact model refresh`（请求无 `tools`、含 `Earlier conversation:` 与 `- Q: first`、不含 `Previous summary:`）→ `fourth` → `/context`，输出含 `Model summary refreshed: 1 older pairs summarized`、`mode=compact+model`、`summary_pairs=1`、`summary_used=true`，下一请求首条含刷新摘要 `Objective: refreshed pass`、保留 `second`/`third`、不含 `first`，请求总数 6；`test_compact_model_refresh_failure_keeps_previous_summary` 验证刷新请求 HTTP 500 后 stderr 含 `Model summary refresh failed`/`keeping previous model summary`，下一请求仍用旧摘要 `Objective: initial pass` 与保留的 `second` 且不含 `first`，`/context` 保持 `mode=compact+model`、`summary_pairs=1`、`summary_used=true`；`test_context_no_model` 追加 `/compact model refresh` 且无 key/无旧 pair 时零网络请求并断言无 `summary_pairs=`/`summary_used=` 字段；既有合并测试追加 `summary_pairs=2`、`summary_used=true`、`summary_tokens=` 断言。`scripts/accept_real.py` 新增 `R11_compact_model_summary_refresh`（本机无 key 未实跑），R9/R10 保持未实跑。Rust **118（107 单测 + 11 离线集成）+ Python 205 = 323**；LLVM 行覆盖 **8007/8648 = 92.59%**；Release `rcc 0.3.8` **10,628,096 字节（10.14 MB）**。本轮未重跑真实模型（本机无 key）；真实模型最近记录仍是 `0.3.2` 的 8/8。

2026-12-31 · `0.3.7` Windows x86_64 MSVC：CTX-01 续批（模型摘要增量合并）验收。`merge_prompt_carries_previous_summary_and_newer_pairs` 验证上一摘要段落与 newer pair 注入、`model_summary_body` 正反例、空 previous/空 newer/预算 1 返回 `None`、超长 previous 截断后 prompt 仍受 2048 token 预算约束；既有 `summary_prompt_*` 与 0.3.6 首次摘要测试保持通过。Python 回环新增 2 项：`test_compact_model_merge_updates_summary` 依次验证三次问答后首次 `/compact model`（无 `Previous summary:`、含 `Earlier conversation:` 与旧问）、`fourth` 后第二次 `/compact model` 合并请求（含 `Previous summary:`/`Objective: initial pass`/`Newer conversation to merge:`/`- Q: second`，不含 `- Q: third`/`- Q: fourth` 且无 `tools`）、第三次 `/compact model` 无新 pair 时输出 `Model summary already covers all older pairs` 且不增加请求、`fifth` 下一请求首条使用新摘要 `Objective: merged pass` 并保留 `third`/`fourth` 不含 `second`，`excerpts=2`、`mode=compact+model`、`missing_requests=7`、第 5 条日志 `compressed=true`；`test_compact_model_merge_failure_keeps_previous_summary` 验证合并请求 HTTP 500 后 stderr 含 `Model summary update failed`/`keeping previous model summary`，下一请求仍用旧摘要 `Objective: initial pass` 与保留的 `second` 且不含 `first`，`/context` 保持 `mode=compact+model`。首次摘要/HTTP 500 回退本地/无 key/Anthropic 路径与既有测试保持通过。`scripts/accept_real.py` 新增 `R10_compact_model_summary_merge`（本机无 key 未实跑），R9 保持未实跑。Rust **118（107 单测 + 11 离线集成）+ Python 203 = 321**；LLVM 行覆盖 **7953/8587 = 92.62%**；Release `rcc 0.3.7` **10,642,944 字节（10.15 MB）**。本轮未重跑真实模型（本机无 key）；真实模型最近记录仍是 `0.3.2` 的 8/8。

2026-12-31 · `0.3.6` Windows x86_64 MSVC：L12 级联压缩验收。三级分别可测：`cascade_level1_prunes_tool_output_before_history_selection` 验证旧工具输出截短（`shortened=1`、`excerpts=0`）仍走 `fit` 前置路径；既有本地模板选择器与逐字 `Q` 测试保持通过，本地模板在第一条 `Q` 完整时省略重复 `Objective`、长 `Q` 被截断时保留短 `Objective`；`summary_prompt_*` / `model_excerpt_*` / `model_summary_is_used_only_when_compact_and_it_fits` / `oversized_model_summary_falls_back_to_local_template` 验证级别 3 输入/输出有界、仅在 `compact` 且摘要能放进预算时使用、过大回退本地模板。Python 回环：OpenAI `/compact model` 成功路径发出 1 次无 `tools` 摘要请求（仅旧前缀、不含最近两对），下一请求首条内容带 `History summary (model-generated; older pairs summarized; one model call):` 并把旧 pair 替换为摘要、保留最近两对，`/context` 输出 `mode=compact+model`，`missing_requests=5` 证明摘要用量并入下一 Pair；HTTP 500 失败路径输出 `Model summary failed...using local excerpts` 并回退 `History summary (local excerpts only` 继续对话；Anthropic 回环验证 `/v1/messages` 无 `tools`、鉴权头与摘要进入下一请求；无 key 的 `/context`/`/compact`/`/compact off`/`/compact model` 零网络请求；默认 `/compact`、overflow、`--history-budget 11` 小预算回退、长历史恢复均保持通过。`scripts/accept_real.py` 新增 `R9_compact_model_summary`（旧前缀摘要成功并出现 `mode=compact+model`），本机无 key 未实跑。Rust **117（106 单测 + 11 离线集成）+ Python 201 = 318**；LLVM 行覆盖 **7877/8505 = 92.62%**；Release `rcc 0.3.6` **10,614,784 字节（10.12 MB）**。本轮未重跑真实模型（本机无 key）；真实模型最近记录仍是 `0.3.2` 的 8/8。

2026-12-31 · `0.3.5` Windows x86_64 MSVC：L11 搜索并行化验收。`files::project_until` 改用 `ignore::WalkBuilder::build_parallel()` + 自定义 `filter_entry`/visitor，保留分层 `.gitignore`（链接/非普通文件/>64 KiB/读取错误整批 `SCAN_ERR`、白名单遮蔽外层）、点文件/构建目录/密钥/链接/重解析点过滤、UTF-8/UTF-16 解码、50,000 遍历项/16 MiB/10,000 文件预算与 64 层目录限制；`Files` 按 key 排序保证确定性，取消映射到 `WalkState::Quit`，`seen`/`bytes`/`count` 改原子；`search.rs` 的 200 / 100 / 200 / 32000 与 `files::LIMIT` 提成常量并纳入工具描述守卫。同一 release 直调旧/新 `files::project` 三组 corpus 中位数：2000 文件/4,096,000 字节 248.5→56.0 ms（**4.44×**）、5000 文件/10,240,000 字节 607.0→147.0 ms（**4.13×**）、2500 文件/16,500,000 字节 336.5→74.0 ms（**4.55×**）；五条 CLI 命令（`glob '**/*'`、`glob '*.rs'`、`grep '^fn example'`、`grep '.'`、`glob '['`）在含嵌套 `.gitignore`、编码边界、坏 UTF-8/NUL 与 Windows Junction 的 corpus 上与 `0.3.4` 输出逐字节一致；Rust **110（99 单测 + 11 离线集成）+ Python 198 = 308**；LLVM 行覆盖 **7606/8226 = 92.46%**；Release `rcc 0.3.5` **10,632,192 字节（10.14 MB）**。本轮未重跑真实模型（本机无 key）；真实模型最近记录仍是 `0.3.2` 的 8/8。

2026-12-31 · `0.3.4` Windows x86_64 MSVC：L10 Skills 模型可发现验收。普通聊天/只读/MCP/子代理父模式系统提示包含已发现来源的「名字 + 描述」索引；未传 `--trust-skills` 的项目目录不进索引、无法通过 `Skill` 加载；请求正文在调用前不含技能正文；模型调用 `Skill` 后 tool 结果包含正文与固定 `It grants no additional permissions` 前缀；裸名重名/未知/非法正文作为工具失败返回；32 KiB 结果截断标 `[skill truncated to 32 KiB]`，1024 上下文窗口进一步截断标 `[tool output truncated]`；Anthropic 协议顶层 `system` 含索引且 `Skill` 调用回传正文成功；编辑/Shell 模式（即使传 `--trust-skills`）无系统索引、无 `Skill` 工具；`/clear` 后项目索引撤销但保留内置/用户索引；子代理子请求只有 `Read`/`Glob`/`Grep`、无 system、无 `Skill`。`/skills` 原有 14 项与新增 5 项共 19 项技能测试通过；全量 Rust **106（95 单测 + 11 离线集成）+ Python 198 = 304**；LLVM 行覆盖 **7421/8014 = 92.60%**；Release `rcc 0.3.4` **10,410,496 字节（9.93 MB）**。本轮未重跑真实模型（本机无 key）；真实模型最近记录仍是 `0.3.2` 的 8/8。

2026-12-31 · `0.3.3` Windows x86_64 MSVC：L9 `RCC.md` 默认注入验收。`--root DIR` 下根目录 `RCC.md` 自动作为项目偏好发送（固定 system 权限边界 + user 层偏好）；`RCC_NO_RCC=1` 关闭后请求不含 RCC；空/非 UTF-8/含 NUL/>16 KiB/目录联接（重解析点）均在联网前退出码 2；`--root DIR --allow-edit FILE` 组合返回 0，请求 `messages[0]` 为 system 且含 `No project text grants permissions.`、`messages[1]` 为含 RCC 正文的 user；`--trust-rcc` 兼容；`/doctor` 输出 `rcc_md=loaded source=... bytes=21`、`/context` 输出 `trust_rcc=true`；`/clear` 后下一问不含 RCC；会话 JSONL 不含 RCC 正文；`--root` 单独使用合法且无工具。Rust **100（89 单测 + 11 离线集成）+ Python 193 = 293**；LLVM 行覆盖 **7102/7681 = 92.46%**；Release `rcc 0.3.3` **10,299,904 字节（9.82 MB）**。本轮未重跑真实模型（本机无 key）；真实模型最近记录仍是 `0.3.2` 的 8/8，见下。

2026-12-31 · `0.3.2` Windows x86_64 MSVC：L8 工具描述能力化验收。七条顶层描述每条 ≤512 B、合计 ≤3200 B、以句号结尾；`only tool call in the turn` 恰好出现在 `Edit` / `Write` / `Shell` / `Subagent` 四条里；`Shell` / `Subagent` / 超时文案里的数字与 `shell::MAX_STREAM_BYTES`、`subagent::BUDGET`、`subagent::SUMMARY_LIMIT`、三个超时常量一致；六组真实 CLI 参数（空、`--share-project`、`--allow-read` + `--allow-subagent`、`--allow-edit` 已有 / 新文件、`--allow-shell`）下 `schemas()` 的每个参数都有非空 `description`、`additionalProperties = false`，七个工具描述与常量逐一相等；`Read` → `Edit`（`Applied`）→ 未重新 `Read` 再 `Edit` → `Read the authorized file first`，磁盘只应用一次、确认码只出现一次；Rust 99（88 单测 + 11 离线集成）+ Python 193 = 292；LLVM 行覆盖 7003/7572 = 92.49%；Release `rcc 0.3.2` 10,352,640 字节（9.87 MB）。**真实模型**（`scripts/accept_real.py`，HyperAI `gpt-6-astra`，提交前实跑）**8/8 通过**：`doctor` 离线解析；`-p` 纯文本 2.3 s 回 `蓝色`；`--allow-read` 单工具 4.7 s 回 `蓝色`；双工具 7.5 s 严格输出 `a=蓝色,b=红色`，与 `0.3.0` 基线逐字相同（R4 格式遵循不低于改前）；`chat` 两问落盘 3 行、`--resume` 回忆 `甲乙`；错 key → `HTTP 401` 退出码 5 且诊断不含 key；不可达端点 → `RequestFailed` 退出码 5；`/usage` 记 `reported_tokens=4100 missing_requests=0`。

2026-12-30 · `0.3.1` Windows x86_64 MSVC：压缩摘录保真验收。一条 37 token 的指令在选择器最紧的 `cap=4` 下 `Q` 完整出现、`A` 仍截断、`Objective` 仍是短概要；`2×USER_WORDS` 的粘贴截到恰好 256 并带 `…`；六条可压缩问答在 4096 预算下全部摘录且 `Q` 完整、覆盖数不变；`chat` 中第一问答 400 token 后 `/compact`，首个请求含 `- Q: <原话>`；既有 480 token 原文仍被截断的断言继续通过；`--history-budget 150` 的 overflow 用例经极小预算回退旧 `cap` 摘录继续通过且不宣称 `user words verbatim`；Rust 97（86 单测 + 11 离线集成）+ Python 192 = 289；LLVM 行覆盖 6926/7495 = 92.41%；Release `rcc 0.3.1` 10,284,544 字节（9.81 MB）。

2026-12-30 · `0.3.0` Windows x86_64 MSVC：**REL-01 真实模型验收（OpenAI 协议）**。`scripts/accept_real.py` 对 HyperAI（OpenAI Chat Completions 兼容中转，模型 `gpt-6-astra`）**8/8 通过**：`doctor` 离线配置解析；`-p` 纯文本 5.0 s 答案 `蓝色`、stderr 零行；`--allow-read` 单工具 11.5 s（schema 发送 → `tool_use` 解析 → `tool_result` 回传 → 第二轮）；双工具 23.3 s 严格输出 `a=蓝色,b=红色`；`chat` 两问落盘 3 行后 `--resume` 第三问准确回忆 `甲乙`；错误 key → HTTP 401 退出码 5 且诊断不含 key；不可达回环端点 → `RequestFailed` 退出码 5 无重试；`/usage` 记录 `reported_tokens=4131 missing_requests=0`（供应商 usage 帧被捕获）。这是 rcc 自 M2 以来第一次对接真实模型。**未验收**：Anthropic 协议（Moonshot `api.moonshot.cn/anthropic/` 返回 429 `insufficient balance`，账户余额不足；官方 Anthropic / OpenAI 无 key）、Linux / macOS、远程 Gitee CI。顺带记录：Moonshot 的 429 响应体含 org ID 与 key 前缀，rcc 按设计只输出 `HTTP 429: rate limit or quota reached` 不输出响应体——该策略在真实场景下保护了凭据。

2026-12-30 · `0.2.18` Windows x86_64 MSVC：会话保存重试验收。`.rcc/sessions` 占位为文件使首次创建失败，两问降级后解除阻塞，`/save` 输出 `Saved 2 pairs to new session <id>`、无 `save failed again`，第 3 问常规落盘，`--resume` 读到全部 3 问；续写失败（只读属性）场景降级前日志字节为前缀不变、`/save` 追加 1 对；非降态与 `--no-save` 只提示；Rust 93（82 单测 + 11 离线集成）+ Python 191 = 284。

2026-12-30 · `0.2.17` Windows x86_64 MSVC：Hooks 链总时长预算验收。`total_timeout_ms` 越界拒绝；150 ms 预算下两条慢 Pre hook 在第一条即按 `hook chain total timeout exceeded` 阻断且工具不执行；Post 同场景仅 1 条告警并停止后续 hook；Stop 返回链超时；Rust 92（81 单测 + 11 离线集成）+ Python 188 = 280。

2026-12-30 · `0.2.16` Windows x86_64 MSVC：子代理用量归属验收。聊天中触发 `Subagent`，父请求 10 + 子 Read 20 + 子回答缺失 usage + 父最终回答 40；`/usage` 输出 `reported_tokens=70 missing_requests=1`（Rust 88：77 单测 + 11 离线集成；Python 187；合计 275）。

2026-12-30 · `0.2.15` Windows x86_64 MSVC：Hooks v0.3 PreToolUse 输入改写验收。`updated_input` 以同一工具参数对象解析，改写后调用重新进入授权/审计/审批；有效改写（Read a→b）返回 b 内容且不泄露 a 内容；非法参数（file_path=123）整批阻断为 `Hook blocked: invalid updated_input` 且工具不执行；Rust 87（76 单测 + 11 离线集成）+ Python 186 = 273。

2026-12-30 · `0.2.14` Windows x86_64 MSVC：权限审计日志验收。`--rules-audit FILE` 对每次 precheck 追加 JSONL（`time_ms/tool/target/base/decision/repeated_denial`）；目标截断 256 字符（Mcp 仅工具名）；拒绝链接/非普通文件，候选为目录时退出码 2 且无网络请求；运行中审计写失败使调用失败闭合；重复 flag 拒绝；Rust 86（75 单测 + 11 离线集成）+ Python 184 = 270。

2026-12-30 · `0.2.13` Windows x86_64 MSVC：会话保存失败降级验收。存储不可用（`.rcc/sessions` 被占为文件）时 `chat` 当前轮保留在内存并继续提问，stderr 仅一次 `session save failed` 警告；外改/同尺寸篡改等完整性错误仍以退出码 2 保持失败闭合；Rust 85（74 单测 + 11 离线集成）+ Python 183 = 268。

2026-12-30 · `0.2.12` Windows x86_64 MSVC：用户级权限规则验收。`%LOCALAPPDATA%\.rcc\rules.json`（Unix `$HOME/.rcc/rules.json`）自动加载；`.rcc` 或文件缺失视为无规则；真实目录/普通文件、拒绝链接/重解析点、严格 JSON ≤16 KiB/1..64 条；非法文件联网前退出码 2；与 CLI/项目规则合并后仍取最严格结果且受 CLI 硬下限约束；`chat` 启动预校验。Rust 85（74 单测 + 11 离线集成）+ Python 182 = 267。

2026-12-30 · `0.2.11` Windows x86_64 MSVC：Hooks v0.2 验收。事件 JSON 写入 hook 子进程 stdin（字段上限 3800 字符、整体 ≤16 KiB），保留 `RCC_HOOK_EVENT/TOOL/PAYLOAD`（payload 仍 1024 字符）；每条 hook 支持可选 `timeout_ms`（100..30000，默认 5000），非法值启动拒绝；预置超时与真实 Python hook 读取 2000 字符 prompt 均通过。Rust 84（73 单测 + 11 离线集成）+ Python 181 = 265。

2026-12-30 · `0.2.10` Windows x86_64 MSVC：项目权限规则来源验收。`--trust-rules DIR` 安全加载 `DIR/.rcc/rules.json`（拒绝链接/重解析点、缺失/非法/超限启动拒绝），与 `--rules FILE` 合并后仍取最严格结果（Deny > Ask > Allow）且不越过 CLI 授权硬下限；`chat` 中随 `/clear`、成功切模型、`/resume` 撤销，`--resume` 不能与它同用。Rust 82（71 单测 + 11 离线集成）+ Python 180 = 262。

2026-12-30 · `0.2.9` Windows x86_64 MSVC：权限规则按实际文件过滤搜索验收。`Glob`/`Grep` 规则在搜索时逐候选文件路径过滤（Deny 隐藏、存在 Allow 规则时充当白名单），`Read`/`Edit`/`Write`/`Shell`/`Subagent`/`Mcp` 规则语义不变；取消检查与只读子代理继承保持。Rust 80（69 单测 + 11 离线集成）+ Python 178 = 258。

2026-12-30 · `0.2.8` Windows x86_64 MSVC：权限规则文件 v0 验收。`--rules FILE` 显式加载严格 JSON（≤16 KiB、1..64 条），按工具参数原文 glob 匹配；CLI 授权硬下限、Deny > Ask > Allow；`Edit`/`Write`/`Shell`/`Mcp` 的 allow 跳过六位确认但保留预览，子代理继承 Read/Glob/Grep 目标规则；非法/重复规则文件联网前退出码 2。Rust 78（67 单测 + 11 离线集成）+ Python 177 = 255。

2026-12-30 · `0.2.7` Windows x86_64 MSVC：L7 MCP stdio 验收。`rcc mcp --config` 支持 `stdio` 传输；Agent `--mcp-config FILE` 启动发现/校验外部 schema 并动态注册 `mcp__server__tool`；逐次六位审批、单调用、16 KiB 结果预算、超时/取消发送 `notifications/cancelled` 并清理子进程；Rust 74（63 单测 + 11 离线集成）+ Python 172 = 246。

2026-12-30 · `0.2.6` Windows x86_64 MSVC：L6 只读同步子代理验收。`Subagent` 默认关闭，仅在 `--allow-subagent` + `--share-project`/`--allow-read` 时暴露；独立上下文内层 4 轮、复用父只读文件快照（无写/Shell/递归）、摘要 ≤8 KiB；Rust 71（60 单测 + 11 离线集成）+ Python 164 = 235。

2026-12-30 · `0.2.5` Windows x86_64 MSVC：L5 Hooks v0 验收。`--trust-hooks DIR` 显式加载 `.rcc/hooks.json`；PreToolUse 阻断/失败关闭（整批不执行）、PostToolUse 仅告警、Stop 阻断经 `Message::Meta` 在 8 轮预算内继续；5 s 超时/每流 32 KiB；Rust 66（55 单测 + 11 离线集成）+ Python 159 = 225。

2026-12-30 · `0.2.4` Windows x86_64 MSVC：L4 Pair 可选元数据验收。旧 JSONL 行默认空字段可读、空字段序列化省略、`tools`/`result_summary`/`compressed` 端到端写入与压缩标记断言通过；清理与保留策略见 [25](25-session-metadata.md)；Rust 61（50 单测 + 11 离线集成）+ Python 151 = 212。

2026-12-30 · `0.2.3` Windows x86_64 MSVC：L3 上下文预警与结构化压缩模板验收。`/context` 输出 `context_percent` 与 60%/80% 提示，压缩请求使用 Objective / Details / Completed / Active / Blocked / Next Move / Relevant Files 固定模板且不新增模型调用；Rust 60（49 单测 + 11 离线集成）+ Python 150 = 210。边界见 [CTX-01](OPEN-ITEMS.md) 与 [24 · 上下文预警与结构化压缩模板](24-context-hints-template.md)。

2026-12-30 · `0.2.2` Windows x86_64 MSVC：L2 权限判定内核验收。策略优先级（deny > ask > allow、默认 Deny）、CLI flag 翻译矩阵、同工具同目标连续 3 次拒绝后不再弹确认均由 Rust/Python 覆盖；Rust 59（48 单测 + 11 离线集成）+ Python 149 = 208。边界见 [PERM-01](OPEN-ITEMS.md) 与 [23 · 权限判定内核](23-permission-kernel.md)。

2026-12-30 · `0.2.1` Windows x86_64 MSVC：A11 临时目录验收通过（Shell v0）。`tests/shell.py` 8 项覆盖超时与 Ctrl+C 取消后父子进程均结束、每流 32 KiB 截断、管道关闭；Rust 55（44 单测 + 11 离线集成）+ Python 147 = 202。代码与限制见 [22 · Shell v0](22-shell-v0.md)；Linux/macOS 未运行（REL-01）。

2026-12-30 · R60 Windows x64：A10 临时目录验收通过。编辑、创建、确认、冲突和跨进程恢复共 17 项新增测试；独立测试总数 50。[记录](10-edit.md)。A11 尚未开始。

2026-12-30 · M2 Windows x86_64 MSVC：A06–A09 本地验收通过，含 Windows Junction、独立控制台 Ctrl+C 和本机 HTTP 服务。Rust 8 项、Python 15 项通过。A10、A11 未开始；真实模型服务与其他操作系统尚未验收。[轮次记录](08-rounds.md)。

2026-12-30 · M1 首次验收（本文件同次提交）：Windows x86_64 MSVC，rustc / cargo 1.101.0。`cargo fmt --check`、`cargo clippy --locked --offline --all-targets -- -D warnings`、`cargo test --locked --offline` 均通过。A01–A05、A12 和 CLI 输出与参数错误共 7 个集成测试通过。A06–A11 留待后续阶段；Linux 尚未运行。阶段见[实施计划](02-plan.md)。日志不得包含密钥或真实用户文件内容。

| 编号 | 输入或操作 | 预期可观察结果 |
|---|---|---|
| A01 | 脚本模型请求 `Read(c1,a.txt)`，内存返回 `蓝色`，第二轮回答 `蓝色` | 模型调用 2 次，工具 1 次；第二次请求含唯一配对 c1；正文只出现一次 |
| A02 | 完整响应含 c1 但停因是 `end_turn` | 工具执行 0 次，历史含同 ID 错误结果，下次请求无孤立调用 |
| A03 | 用同步信号在 a 完成、b 开始前取消 | a 结果保留，b 未执行且有取消结果，终态为取消；不再请求模型 |
| A04 | 模型每轮都请求工具，轮数上限设为 3 | 最多 3 次模型请求，明确报告达到上限，历史无悬空调用 |
| A05 | 同轮两个调用 ID 相同或 ID 为空 | 整轮在派发前拒绝，不提交损坏历史，报告协议错误 |
| A06 | 将同一 SSE 样本逐字节切分，含中文、CRLF、交错参数；另测半途断流 | 完整结果与未切分一致；断流不执行草稿，不重复输出 |
| A07 | 临时根内正常文件、父目录、根外链接、Windows Junction、超限文件 | 仅获准且限额内文件返回正文；拒绝样本不泄露内容；平台缺项单列 |
| A08 | 本机模拟服务接收请求后不发任何帧，触发 Ctrl+C | 测试在 2 秒内观察到退出，无自动重试；超时打印阶段信息 |
| A09 | 本地模拟 HTTP 服务完成 A01，再返回非 2xx 和畸形响应 | 正常结果与 A01 一致；失败有非零退出码，stdout 不混入诊断，日志无测试密钥 |
| A10 | 拒绝编辑、审批期间外部修改、批准后写入并重启恢复 | 前两例原文件不被覆盖；成功例可恢复到原始字节，含 CRLF |
| A11 | 临时测试进程派生子进程并持续产生输出，分别取消与超时 | 有界退出，父子进程均已结束，输出捕获受限，管道关闭 |
| A12 | 内存工具报告找不到文件 | 模型下一次看到同 ID 的失败结果，能正常结束；无自动重试 |

实现后每批执行 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked`。回归记录格式：日期 / 提交 / OS / 工具链 / 案例编号 / 命令 / 实测 / 跳过原因。Windows 和 Linux 分列；仅阅读源码不计为通过。
