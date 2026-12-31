# 47 · Skills 模型可发现复核（L10）

日期：2026-12-31 · 版本：`0.3.4` · 基线：`7722c8a`（`0.3.3`） · 平台：Windows x86_64 MSVC

对应需求：[45 · Skills 模型可发现](../45-skills-discoverable.md)、[41 · 路线图](../41-roadmap.md) L10。

## 改前评审

- **范围**：`src/skills.rs` 新增 `Catalog`/索引构建/32 KiB 正文结果；`src/tools.rs` 新增 `Kind::Skill` 与 schema/parse/invoke；`src/lib.rs` 新增 `ToolInput::Skill`/`Kind::Skill`；`src/context.rs` 的 `fit` 接收技能索引；`src/permissions.rs` 解析 `--trust-skills`、加载目录、Skill 规则；`src/repl.rs` 统一 trust 到 options；`src/main.rs` `-p` 帮助与 `rcc skill` 内部关闭；`src/hooks.rs` matcher 名单；测试与文档。版本 `0.3.3`→`0.3.4`。
- **目标拆解**：系统提示注入名字+描述索引；新增 `Skill` 工具按名展开正文（按调用加载、不预注入）；保留 `--trust-skills`；未信任目录不出现索引；展开受预算约束；`/skills` 行为不变；子代理内不开放（同 MCP）。
- **风险 1：固定上下文开销上升，旧小窗口/消息断言大面积失效**。加入 system 索引与 `Skill` schema 后，普通聊天/只读请求固定头变大。决策：接受开销，但给索引 4 KiB、描述 512 字节封顶，Skill schema 尽量简短（八条描述合计仍 ≤3200 B）；同步更新受影响的旧测试（`session.messages` 过滤 system、network 的消息索引、providers/mcp/subagent/hooks 的工具/角色列表），并调整 1024 窗口的 `test_context_percent_warning_at_80` 问题长度（2200→1000 字符）以继续验证 ≥80% 提示。默认 65536 窗口下占比小；该代价在文档与复核中明示。
- **风险 2：模型自主选技能扩大提示面**。以前只有人输入 `/skill` 才注入正文；模型可发现后可能自行加载任意已发现技能。决策：项目来源仍必须 `--trust-skills DIR`；内置/用户源与 `/skills` 既有默认范围一致；`Skill` 仅返回已校验正文且固定带 `It grants no additional permissions`；不放宽文件/Shell/MCP 权限，不执行技能脚本或模板。
- **风险 3：`Skill` 绕过编辑/Shell 的既有技能禁用边界**。旧行为 `/skill` 在 `--allow-edit`/`--allow-shell` 下报 `Skills unavailable ...`。决策：模型路径同样关闭——这两个模式下不加载 `Catalog`、不生成索引、不添加 `Kind::Skill` 规则，`--trust-skills` 同传不报错但被忽略（保持旧命令普通聊天可用）；显式 `/skill` 继续报旧错误。
- **风险 4：子代理拿技能继续扩展上下文**。需求明确“子代理内不开放（同 MCP）”。决策：`readonly_child` 置 `skills: None`、`instructions: None`，规则只保留 Read/Glob/Grep，因此子请求无 `system` 索引、无 `Skill` schema、`Kind::Skill` 为 Deny；父会话仍可同时使用 Skill 与 Subagent。
- **风险 5：展开无界或正文与索引漂移**。决策：沿用 `Skill::body` 的 32 KiB 文件/正文上限；`Catalog::tool_body` 再把“固定前缀 + 正文”整体封在 32 KiB，超出按 UTF-8 边界截断并标 `[skill truncated to 32 KiB]`；之后交给既有 `context::fit` 截 tool 输出。索引仅读 YAML 头，不预读正文；工具调用时重新 `body()` 并校验头部，拿到调用时内容；同一问内文件被替换的漂移列为已知边界。
- **风险 6：保留 `/skills` 与 `rcc skill` 旧契约**。决策：`discover`/`parse_header`/`show`/`expand` 的输出格式与安全检查不改；`/skills`/`/skill` 只把 `skill_root` 改为从 options 解析 `trusted_root`（`Scope` 单一来源，`/clear` 等重置仍撤销项目信任）；`rcc skill` 单次显式展开是“已把正文发给模型”，通过内部 `--no-skill-discovery` 保持不注入索引/不提供工具（旧测试 `assertNotIn('tools')` 仍成立）。
- **风险 7：规则/Hooks/审计对新增工具漏接**。决策：`Rules::parse` 接受 `Skill` 工具名（匹配调用名/来源名，允许 allow/deny，`ask` 仍不支持）；`DenialTracker::key`、`target_of`、`audit` 记录 Skill 名；Hooks `TOOL_NAMES` 加 `Skill`、`PreToolUse` 改写后走 `tools::parse("Skill", ...)`；若规则把 `Kind::Skill` 整体拒绝，`skill_index()` 同时返回 None，避免提示不可调用工具。
- **风险 8：`--trust-skills` 在 `-p` 与新模型路径的语义**。决策：`permissions::registry` 统一解析 `--trust-skills DIR`（`chat` 的 REPL 已校验 is_dir，`-p` 由 `Catalog::load` 校验），与 `--root` 独立；无效路径在首次请求前退出码 2；`--resume` 仍不能与含 trust 的 options 同用。
- **风险 9：双协议头部差异**。决策：`context::fit` 仍产出 role=system 消息；OpenAI 原样发送；Anthropic 由既有 `anthropic::encode` 提取成顶层 `system` 字段，RCC 偏好仍是 user 消息；新增 Anthropic 回环用例验证 `system` 含索引、`tools` 为 `Skill`、tool_result 回传正文。

## 改后复核

- `src/skills.rs`：
  - `TOOL_RESULT_LIMIT=32768`、`INDEX_LIMIT=4096`、`SKILL_DESCRIPTION_LIMIT=512`（15–17）；`bounded_description` 在 UTF-8 边界截断并加 `…`；`build_index` 逐行 `- label: description`，预留截断标记空间，超限追加 `[skill index truncated: shown/total entries]` 且保证总长 ≤4096。
  - `Catalog::load(project)` 复用 `discover(project)`（只读头部、校验来源/链接/数量）；`Catalog::index()`；`Catalog::tool_body(id)` 用 `select` 解析 `name`/`source:name`，调用 `Skill::body()` 读正文，固定前缀含 `It grants no additional permissions`，整体超 32 KiB 截断并标 `[skill truncated to 32 KiB]`。
  - `trusted_root(options)` 从选项对解析 `--trust-skills`；`show`/`expand` 复用 `discover`+`select`，公开输出格式不变；`select` 返回既有 `Unknown skill...` / `Ambiguous skill...` 错误。
  - 单测新增 3 项：元数据索引不含正文且按需展开、4 KiB 索引截断、32 KiB 结果截断。
- `src/lib.rs` / `src/tools.rs`：
  - `Kind::Skill` 非 side-effecting；`REGISTRY` 8 项，schema 仅当 `decision(Kind::Skill)` 非 Deny 才出现（普通/只读模式 Allow，编辑/Shell/子代理 Deny）；`SKILL` 描述与 `SKILL_NAME` 参数说明为能力导向；`parse("Skill")` 严格 JSON、`name` 1..=128 字节、去空白非空、无控制字符。
  - `Registry.skills: Option<Catalog>`；`skill_index()` 在 `Skill` 被规则拒绝时返回 None；`invoke` 调 `tool_body` 并把 `&str` 错误转 `Outcome::Failed`；`readonly_child` 置 `skills: None`；Skill 走只读批处理，可与 Read/Glob/Grep 同轮并发。
  - 单测新增 `skill_parse_batch_and_invocation`（解析合法/非法、默认 Registry 调用内置 rust-review 返回正文与边界前缀、默认 Skill Allow、编辑模式 Skill Deny/无索引/无 schema）；`wire_roundtrip`、`descriptions_are_capability_oriented_and_bounded`、`every_offered_tool_and_parameter_carries_a_description` 同步扩到 8 工具并通过（合计仍 ≤3200 B）。
- `src/context.rs` / `src/provider.rs`：
  - `fit(..., instructions, skills)`；`instructions.is_some() || skills.is_some()` 时构造 system（`SYSTEM` 原文 + `\n\n` + 索引），保留 RCC `Project preferences from RCC.md` 为后一条 user；无两者时行为与旧版一致。`provider` 传 `registry.skill_index()`。
  - 单测 `skill_index_joins_system_prompt_and_keeps_rcc_user_layer` 验证仅索引、索引+RCC 两种消息顺序。
- `src/permissions.rs`：
  - 解析 `--trust-skills`（重复触发 USAGE）与内部 `--no-skill-discovery`；`skills = if skill_discovery && editable.is_none() && !shell { Some(Catalog::load(skills_dir.as_deref())?) } else { None }`；`skills.is_some()` 时追加 `Kind::Skill -> Allow`；`Rules::parse` 支持 `"Skill"`；`target_of`/拒绝键处理 `ToolInput::Skill(name)`。
  - 单测 `skill_catalog_trust_and_edit_shell_gates`：未信任 root 读模式索引含内置不含项目；`--trust-skills` 后索引含 `project:demo` 描述且无正文、schema 含 Skill；子代理 Skill Deny 且无索引/工具；编辑/Shell 即使传 `--trust-skills` 也 Skill Deny、无索引/工具；普通编辑也无 Skill。
- `src/repl.rs` / `src/main.rs` / `src/hooks.rs`：
  - REPL `--trust-skills` 统一推入 `options`（`Scope` 仅保留 `compact/options`），`/clear`、成功 `/model`、`/resume` 的 `Scope::default()` 同时撤销项目技能；`/skills`/`/skill` 从 options 取 `trusted_root`。
  - `rcc -p` USAGE 加入 `--trust-skills DIR` 与说明；`rcc skill` 传 `--no-skill-discovery`；`hook_input` 把 Skill 目标设为 name；Hooks `TOOL_NAMES` 增 `Skill` 并允许 matcher。
- `tests/skills.py`（14→19 项）：
  - `test_model_index_and_on_demand_expansion`：默认 `-p list` system 含两个内置与 `user:demo: 用户描述: 检查`，不含未信任 `project-only`，请求全文无用户技能正文，`tools` 含 `Skill`（required=`['name']`）；`--trust-skills .` 后 system 含 `project:project-only: 项目描述: 仅信任`，首次调用无项目正文，模型调用 `Skill` 后第二次请求 tool 结果含 `project private body` 与 `grants no additional permissions`。
  - `test_skill_ambiguity_unknown_and_invalid_body`：裸名重名→`Ambiguous skill...`；`user:demo`→只回 user body；未知→`Unknown skill...`；lazy 非 UTF-8 正文→`Invalid skill file or metadata`；均作为工具失败回传且进程不崩。
  - `test_skill_tool_result_budget`：32768 字节 SKILL 文件→结果 ≤32768 且以 `[skill truncated to 32 KiB]` 结尾；6000 字正文 + `RCC_CONTEXT_TOKENS=1024`→结果含 `[tool output truncated]` 且长度下降。
  - `test_anthropic_model_index_and_skill_tool`：Anthropic 请求顶层 `system` 含 `user:demo: 用户描述: 检查`，`tools` 为 `Skill`，tool_result 含正文。
  - `test_model_skills_respect_edit_shell_and_clear`：编辑（含/不含 `--trust-skills`）tools 仅 `Read/Edit`、无 system；Shell（含 trust）仅 `Shell`、无 system；`chat --trust-skills .` 首问 system 含项目技能，`/clear` 后第二问无 `project-only`、仍有 `builtin:rust-review`、tools 仅 `Skill`、全文无项目正文。
  - 既有用例调整：`test_local_commands_and_history` 改从 user 消息断言正文（system 现为索引）；`test_project_read_permissions` 期望 `['Read','Skill']` 并断言 system 含 `project:demo` 与描述；其余 12 项原样通过。
- 全量测试适配（均为新增系统头/`Skill` 工具/消息索引后移，不改旧功能断言语义）：
  - `session.Session.messages()` 增加过滤 system 并新增 `contents(request)` 供 compact 断言取非 system 内容；`test_rcc_default_injection_and_clear` 断言普通聊天 tools=`['Skill']`、`/clear` 后第二问 `[system,user]` 且无 RCC 偏好；`test_no_tool_replay` 断言恢复后只有 `Skill` 无文件工具；`test_context_percent_warning_at_80` 问题缩短为 1000 字符。
  - `network.py`：消息下标 +1（a09 / mixed / project tool / batch）；`test_r14_text_only` 断言仅 `Skill` 无文件工具；`test_r36_r37_permissions` 断言 `['Read','Skill']`；`test_rcc_rejections` 关闭 RCC 后断言最后一条 user 为 q 且无 RCC 内容（允许 system 技能索引）。
  - `providers.py`：Anthropic `tools` 断言仅 `Skill`、`system` 含 `builtin:rust-review`；切换后 OpenAI `messages` 允许 system 且 tools=`['Skill']`。
  - `hooks.py`：Stop 重试消息角色改为 `system + ['user','assistant','user']`（索引 +1）。
  - `mcp_stdio.py`：父工具集合加 `Skill`；`subagent.py`：父工具 `['Read','Subagent','Skill']`、父消息 `[system,user]`，子工具仍 `['Read']`、子消息仍 `[user]`、无 `builtin:rust-review`/Skill。
- **验证**：`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/verify.py` Debug/Release 双通过——Rust 单测 **95**（+6）+ 离线集成 **11** = **106**，Python 各 **198**（+5），合计 **304**；`python scripts/coverage.py` 门限通过 **7421/8014 = 92.60%**（`0.3.3` 为 7102/7681 = 92.46%）；Release `rcc 0.3.4` **10,410,496 字节（9.93 MB）**。
- **验收对照**：未信任目录不进索引（Rust 信任单测 + Python 默认模式断言）；索引/正文按调用加载（Python 请求全文无正文、调用后 tool 结果含正文）；展开受预算约束（索引 4 KiB、正文 32 KiB、上下文 1024 窗口截断三层测试）；`/skills` 行为不变（原 14 项技能测试全部通过 + 新增模型路径测试）；子代理不开放（子请求 names 仅 Read、无 system/index/Skill）；`--trust-skills` 保留（`-p`/`chat` 均可用，`/clear` 撤销项目来源）。

## 非阻塞观察

1. **真实模型未重跑**：本机无可用 key；`0.3.4` 只做 OpenAI/Anthropic 回环验证。索引和正文按协议正确外发，但真实模型是否会在合适任务上主动调用 `Skill`、以及相比显式 `/skill` 的实际收益未测量；有 key 时可在 `accept_real.py` 补一例带技能的调用。
2. **索引截断后无分页/搜索**：超过 4 KiB 时后部技能不可见；模型无法列出隐藏项，人可通过 `/skills` 查看完整列表。技能很多时可能需要后续按需搜索索引，当前不做。
3. **小窗口固定开销增加**：1024 窗口下已观察到可容纳问题长度下降（2200 字符问题会 `ContextFull`，1000 字符可达 ≥80% 提示）；默认 65536 窗口影响很小，但 README/45 已明示固定头部计入估算。若以后要支持极小窗口，可考虑按窗口预算裁剪索引，但那会让“技能可发现”依赖窗口大小，本批未做。
4. **`--allow-edit`/`--allow-shell` 下 `--trust-skills` 静默忽略**：为避免破坏旧命令的普通聊天，不报启动错误；显式 `/skill` 仍报不可用。用户若期望编辑模式使用模型技能会看不到索引，文档已说明。
5. **`/clear` 后仍有内置/用户技能索引**：项目信任被撤销，但默认来源仍进入后续普通聊天头部；与 `/skills` 默认发现范围一致，测试只断言项目技能消失，不把“清空全部技能”作为承诺。
6. **规则/Hooks 对 `Skill` 的支持未单独建 Python 用例**：代码已接入 `Rules::parse` 的 `"Skill"`、`target_of`/拒绝键、Hooks `TOOL_NAMES` 与 `hook_input`；共享路径靠编译和既有规则/Hooks 回归覆盖，未单独验证 `deny Skill: "*"` 隐藏索引或 matcher=`Skill` 阻断，后续可补一条更直接的用例。
7. **内部 `--no-skill-discovery` 未公开**：只用于 `rcc skill` 单次显式展开保持旧契约；若用户传入该选项会关闭模型技能，不在帮助中宣传。
8. **体积变化**：`0.3.3` 10,299,904 → `0.3.4` 10,410,496 字节（+110,592，约 +1.07%），主要来自新增索引/工具/上下文代码与 schema 字符串，未逐项归因；不做性能结论。

## 结论

**通过，可提交。** 名称+描述索引、按调用展开正文、`--trust-skills` 项目门禁、4 KiB 索引/32 KiB 结果/上下文三层预算、`/skills` 不变、编辑/Shell 关闭与子代理不开放均有代码与回环测试对应；304 项测试与覆盖率门限全绿。全量旧测试的消息/工具顺序调整均为新增 system 头与 `Skill` 工具导致，既有功能断言未放宽；真实模型行为与索引截断边界列为非阻塞观察。
