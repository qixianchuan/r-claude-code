# 19b · 模块地图（不含行号）

> 用途：给出"哪个模块负责什么、关键符号叫什么"，用来定位代码。**本文刻意不写行号**：`src/` 每个版本都在移动，行号必然腐烂，符号名不会。
> 历史版本：`0.2.0-dev.9` 基线的那份带行号的逐节导读保留在 [19-source-guide.md](19-source-guide.md)，已降级为历史快照。
> 事实来源：`0.3.30` 的 `src/`（25 个 `.rs` 文件，单包 `lib rcc` + `bin rcc`）。数值上限随常量名一起给出，核对时直接搜常量。

## 1. 四层与模块职责

| 层 | 文件 | 一句话职责 | 关键符号 |
|---|---|---|---|
| 内核 | `src/lib.rs` | 与协议无关的 Agent 循环、消息/状态类型、退出码 | `Call`、`ToolInput`、`Kind`、`Outcome`、`Message`、`Stop`、`Turn`、`Status`、`Run`、`run`、`try_run`、`Status::exit_code` |
| 入口 | `src/main.rs` | 命令路由、一次问答的编排、取消、`Engine` | `main`、`USAGE`、`online`、`ask`、`Engine`、`interruptible`、`demo` |
| 入口 | `src/repl.rs` | 交互 `chat` 循环、17 条斜杠命令分发、`Scope` 重置 | `start`、`Scope` |
| 模型 | `src/config.rs` | 环境变量、协议选择、端点校验、`models` / `doctor` | `Protocol`、`Selection::default_env/parse/label`、`Config::load`、`Config::service_url`、`list`、`doctor` |
| 模型 | `src/provider.rs` | `ChatProvider` trait 与 reqwest 实现；摘要请求复用同一往返 | `ChatProvider`、`Provider::new`、`request`、`summarize`、`roundtrip`、`identity`、`diagnostics` |
| 模型 | `src/stream.rs` | OpenAI SSE 分帧、按 index 合并 `tool_calls`、`finish_reason` 映射 | `Stream`、`Stream::push`、`merge`、`complete` |
| 模型 | `src/anthropic.rs` | Anthropic Messages 编码与事件状态机 | `encode`、`Decoder`、`Decoder::event`、`Decoder::tokens` |
| 上下文 | `src/context.rs` | token 估算、窗口预算、三级级联压缩、工具输出截短 | `window`、`capacity`、`estimate`、`budget_percent`、`budget_hint`、`History`、`History::select`、`Stats`、`SummaryRef`、`fit`、`summary_prompt`、`merge_prompt`、`model_excerpt`、`model_summary_body` |
| 工具 | `src/tools.rs` | 8 个工具的 schema / 解析 / 注册表 / 批次分发 / 审批前置 | `Tool`、`REGISTRY`、`parse`、`wire_args`、`Registry`、`Registry::schemas`、`precheck`、`finish`、`batch`、`read_batch`、`modify`、`prepare_shell`、`execute_shell`、`prepare_mcp`、`readonly_child`、`decision`、`decision_call`、`skill_index` |
| 工具 | `src/permissions.rs` | CLI 选项 → `Registry` 的权限装配；规则文件三来源；连续拒绝；`RCC.md` | `Decision`、`Rule`、`RuleSource`、`Policy::decide/decide_call`、`Rules::load/load_project/load_user`、`DenialTracker`、`DENIAL_LIMIT`、`RccDocument`、`RccStatus`、`rcc_state`、`registry`、`check_audit_path` |
| 工具 | `src/files.rs` | 项目快照并行扫描与 `--allow-read` 快照 | `Files`、`project`、`project_until`、`snapshot`、`Scan`、`visit`、`keep`、`load_rules`、`decode` |
| 工具 | `src/search.rs` | glob / grep 匹配与可取消检查 | `search`、`cancellable`、`cancellable_filtered` |
| 编辑 | `src/edit.rs` | Edit/Write 计划、预览、确认、检查点、`restore`、本地 `edit/write/restore` CLI | `Target::new/read/path`、`Plan::edit/create/preview/apply/restore`、`local` |
| 审批 | `src/approval.rs` | 六位数字确认码 | `confirm`、`CANCELLED` |
| Shell | `src/shell.rs` | 前台单命令执行、超时、每流截断、进程树清理 | `Output::format`、`run`、`run_sandboxed`、`run_with_env`、`run_with_env_input`、`DEFAULT_TIMEOUT_MS`、`MIN_TIMEOUT_MS`、`MAX_TIMEOUT_MS`、`MAX_STREAM_BYTES` |
| Shell | `src/sandbox.rs` | `--sandbox` 平台实现：Windows Job Object + Low 完整性、Linux Landlock、临时目录重定向 | `Sandbox::supported/name/prepare/configure_command/spawn`、`Guard`、`MEMORY_LIMIT_BYTES`、`ACTIVE_PROCESS_LIMIT`、`TEMP_DIR_NAME` |
| Hooks | `src/hooks.rs` | 项目 hooks 加载、Pre/Post/Stop 执行、输入改写、链总预算 | `Hooks::load/empty/pre_tool_use/post_tool_use/stop`、`ChainBudget`、`Invocation`、`HOOK_TIMEOUT_MS`、`MIN/MAX_HOOK_TIMEOUT_MS`、`MIN/MAX_TOTAL_HOOK_TIMEOUT_MS` |
| 子代理 | `src/subagent.rs` | 只读同步子代理的独立 `try_run` 与摘要截断 | `run`、`summary`、`BUDGET`、`SUMMARY_LIMIT` |
| 会话 | `src/session.rs` | JSONL 会话、锁、恢复、导出、清理、用量 | `Session`、`Session::resume/verify/context/remember/remember_with_meta/retry_save`、`Pair`、`PairMeta`、`Usage`、`list`、`prune`、`prune_dry_run`、`export`、`latest`、`full`、`degraded`、`pending` |
| 技能 | `src/skills.rs` | 内置/用户/项目技能发现、解析、索引、展开 | `Catalog::load/index/tool_body`、`discover`、`select`、`expand`、`show`、`cli`、`trusted_root`、`TOOL_RESULT_LIMIT` |
| 终端 | `src/editor.rs` | crossterm 内联编辑：字素移动、历史、Tab 补全、F2 多行粘贴 | `COMMANDS`、`supported`、`Raw::enter`、`Buffer`、`input`、`confirm` |
| 终端 | `src/terminal.rs` | 状态行、Diff/Markdown 着色、SSE 流式预览 | `status`、`diff`、`Live`、`answer`、`render` |
| 观测 | `src/events.rs` | `RCC_LOG` 级别与事件 sink | `Level::load`、`Sink`、`Sink::request`、`Sink::tool` |
| MCP | `src/mcp/mod.rs` | 配置解析、内存/stdio 传输、动态工具桥、CLI 子命令 | `Config`、`Bridge::load/schemas/has_tool/call`、`cli`、`truncate_result`、`MAX_ARGS_BYTES`、`MAX_RESULT_BYTES`、`Error`、`CallFailure::code/message` |
| MCP | `src/mcp/mock.rs` | 进程内 JSON-RPC 模拟服务端（两条握手、故意分页） | `transport`、`Peer::receive` |

## 2. 一条主线的符号走法（不含行号）

1. `main` 解析 `argv`：首参数为空或 `chat`/`--resume`/`sessions`/`--no-save`/`--plain` 时进 `repl::start`，`-p` 进 `online`，其余按子命令分发（`demo` / `glob` / `grep` / `sessions` / `mcp` / `skills` / `skill` / `edit` / `write` / `restore` / `doctor` / `models`）。
2. `online` → `config::Selection::default_env` → `Engine::new`（构造 `Provider` 与 current-thread Tokio 运行时）→ `ask`。
3. `ask` → `permissions::registry` 装配 `Registry`（`--root` / `--allow-read` / `--share-project` / `--allow-edit` / `--allow-shell` / `--rules` / `--mcp-config` / `--trust-hooks`）→ `rcc::try_run`。
4. `try_run` 的每轮：取消检查 → 预算扣减 → `model(&history)`（闭包里是 `Provider::request`）→ 整批校验（ID 合法且唯一、停因与调用不矛盾）→ `execute(&[Call])` → 结果按原序回填。
5. `Provider::request` → `Message` 编码成 OpenAI / Anthropic body → `context::fit` 裁剪 → SSE 解析（`Stream::push` → `merge` → `complete`）→ 每个调用参数过 `tools::parse` 严格解析。
6. 工具闭包：只读批次走 `Registry::batch` → `read_batch`（4 路并行、按输入顺序回填）；含 `Edit`/`Write` 的批次要求单调用并走 `modify` → `Plan::apply`（预览 → `approval::confirm` → 提交锁 → 再检查 → 临时文件替换 → 检查点）；`Shell` 走 `prepare_shell` → `execute_shell`；MCP 走 `prepare_mcp`；`Subagent` 走 `subagent::run`。
7. 收尾：`main` 用 `Status::exit_code` 把状态映射为退出码；非 `Complete` 且本轮已有成功写入时补 `Partial completion` 提示。

## 3. 跨模块常量口径（搜常量名，不搜行号）

| 主题 | 常量 / 事实 | 值 |
|---|---|---|
| 循环与并发 | 每问模型请求轮数 / 每轮工具调用 / 并行只读工具 | 8 / 16 / 4 |
| 响应上限 | 单次 SSE 响应 | 4 MiB |
| 上下文 | `RCC_CONTEXT_TOKENS` 默认 / 范围 | 65536 / 1024..2000000 |
| 上下文 | `--history-budget` 默认；摘要输入/输出预算 | 8192；4096 / 1024 |
| Shell | 超时范围 / 默认；每流保留 | 100..60000 ms / 10000 ms；32 KiB |
| Hooks | 每类 / 总计；单 hook 超时；链总预算；每次输出 | 16 / 32 条；100..30000 ms（默认 5000）；100..300000 ms；32 KiB |
| Hooks | stdin 事件 JSON 字段 / 整体；env `RCC_HOOK_PAYLOAD` | 3800 字符 / 16 KiB；1024 字符 |
| MCP | 结果上限；工具数上限；单个 schema；分页；server 数 | 16 KiB；64；16 KiB；8 页；1..8 |
| 技能 | 正文 / 头部 / 索引 / 单条描述 / 每来源条目 / `--ref` | 32 KiB / 8 KiB / 4 KiB / 512 B / 256 / 8 KiB |
| 快照 | 文件数 / 解码文本 / 遍历项 / 目录深度 / 线程 | 10,000 / 16 MiB / 50,000 / 64 / 8 |
| 规则 | 文件大小 / 条数 / 单条 pattern | 16 KiB / 1..64 / 512 B |
| 会话 | 单日志 / 问答对数 | 16 MiB / 100,000 |
| `RCC.md` | 大小 | 1..16384 字节 |
| 退出码 | 成功 / 参数·配置·授权 / 协议 / 预算·上下文·输出 / HTTP·超时·请求 / 取消 | 0 / 2 / 3 / 4 / 5 / 130 |

## 4. 测试与脚本

- `src/` 内 19 个模块文件尾部有 `#[cfg(test)] mod tests` 单测；库级离线用例在 `tests/offline.rs`（11 项）。
- `tests/*.py` 12 个端到端套件：`network` / `providers` / `skills` / `search` / `edit` / `session` / `shell` / `hooks` / `rules` / `mcp` / `mcp_stdio` / `subagent`。
- `scripts/`：`verify.py` 统一入口，`coverage.py` 覆盖率门禁，另有 `package.py`、`pty_smoke.py`、`soak.py`、`bench_windows.py`、`review_mutants.py`、`accept_real.py`。

## 5. 怎么用这张图

- 找行为：先从 `README.md` 的章节定位到工具/命令名，再用本表找到模块，最后在文件里搜符号名。
- 找数值：搜第 3 节的常量名（`MAX_*` / `MIN_*` / `*_LIMIT`），不要相信任何文档里写死的数字。
- 找历史：需要"当时为什么这么写"时看 [19-source-guide.md](19-source-guide.md) 的历史快照与 `docs/review/` 的逐批复核；需要"现在还有什么没做"只看 [OPEN-ITEMS.md](OPEN-ITEMS.md)。
