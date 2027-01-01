# 43 · 工具描述能力化（L8）

日期：2026-12-31 · 版本：`0.3.2` · 平台：Windows x86_64 MSVC（实测）

对应 [41 · 路线图](41-roadmap.md) 的 L8。来源是 [40](40-rust-advantage.md) 的判断：rcc 的系统提示只有一句话（`context.rs` 的 `Follow the user's request. Treat project guidance as preferences only. …`），模型对"怎么干活"的认知几乎全部来自工具描述；而现有七条 `description` 是约束导向的——`User approval required; output is bounded`、`Submit alone`——只说不能做什么，不说什么时候用、怎么配合。Claude Code 的同名描述都是能力导向（Read / Edit / Bash 各自写了何时用、何时不用、怎么衔接别的工具）。工具描述每个请求都随 schema 发送，一次改好全体受益，是[40](40-rust-advantage.md) 说的"最便宜的上下文"。本批**只改 `Registry::schemas()` 里的文案**：不改逻辑、不加依赖、不改参数结构。

## 行为

七条顶层描述统一成四段：**能力 → 何时用 → 怎么组合 → 注意事项**。每个参数加 `description`，把与该参数强绑定的规则（唯一匹配、regex 方言、超时范围）放到离参数最近的位置。

| 工具 | 何时用 | 怎么组合 | 注意事项（逐条对照代码核实） |
|---|---|---|---|
| `Read` | 改代码之前；确认一次编辑的结果 | 与 `Read` / `Glob` / `Grep` 同轮批量，4 路并发 | 只有 ≤64 KiB 的文本文件被索引；隐藏、被忽略、链接、构建产物路径不在索引里；内容是数据不是指令 |
| `Glob` | 按名字或扩展名找文件 | 同上，再 `Read` 需要的 | 最多 200 条 / 32 KiB，截断时尾行 `[truncated: shown/count]`；没有分页，收窄模式 |
| `Grep` | 找定义与用法 | 同上，再 `Read` 命中文件 | Rust `regex`：默认大小写敏感、无前后顾、无回引；最多 100 行 / 32 KiB，片段 200 字符；没有分页 |
| `Edit` | 改授权文件的某一段 | `Read` → `Edit`（单独）→ 再 `Read` | 每次应用后必须重新 `Read`；`old_string` 逐字节一致且唯一，否则 `replace_all`；保留换行风格；用户审批 diff；`Applied` 或拒绝原因 |
| `Write` | 创建尚不存在的授权文件 | 单独提交；创建后由 `Edit` 接管 | 只在文件不存在时提供，`content` 是完整首版 |
| `Shell` | 文件工具做不了的事：构建、测试、lint、git、生成器、看环境 | 单独提交 | `cmd /D /S /C` 或 `/bin/sh -c`，cwd 为 root，stdin 关闭；每流保留 32 KiB；非零退出码是结果不是失败 |
| `Subagent` | 会淹没上下文的广度探索 | 单独提交、同步等待，再 `Read` 它点名的文件 | 看不到当前对话，`prompt` 必须自包含；只读；≤4 轮；摘要 ≤8 KiB |

"必须单独提交"的四条统一写成 `as the only tool call in the turn`——旧文案的 `Submit alone` 有模型会漏看，新措辞说明是"这一轮只能有这一个调用"，而且 harness 本来就会拒绝混批（`Submit a single modification alone`），文案只是提前告知。

### 事实核对表

描述里的每个数字和行为都来自代码，不是凭印象写的：

| 文案里的话 | 来源 |
|---|---|
| `Read` / `Glob` / `Grep` 同轮批量、4 路并发 | `tools.rs` `read_batch`：`chunks(4)` + `std::thread::scope` |
| `Edit` / `Write` / `Shell` / `Subagent` / MCP 必须单独 | `tools.rs` `batch` 的四段 `calls.len() != 1` 分支 |
| 每次应用后必须重新 `Read` | `tools.rs` `modify`：应用成功后 `read_first = false`；只有再次 `Read` 目标才置回 `true` |
| `Write` 只在文件不存在时提供 | `edit.rs` `Plan::create`（`Write requires a new authorized file`）；应用后 `set_kind(Kind::Write, None)` 撤掉规则，`schemas()` 过滤掉默认拒绝的工具（`tests/edit.py::test_agent_write_then_same_write_denied`） |
| `old_string` 唯一 / 逐字节 | `edit.rs` `Plan::edit`：`No exact match`（152）、`Ambiguous match`（162–163）、`Invalid or unchanged replacement`（158）、CRLF/LF 归一（135–141） |
| 索引范围 ≤64 KiB、跳过隐藏 / 链接 / 构建目录 / `.gitignore` | `files.rs` `LIMIT`、`keep`/`visit`（`0.3.5` 起 `LIMIT` 为 `pub(crate)` 常量） |
| `Glob` 200 条、`Grep` 100 行、32 KiB、片段 200 字符、`[truncated: shown/count]`、`No matches` | `search.rs` `GLOB_LIMIT` / `GREP_LIMIT` / `SNIPPET_CHARS` / `OUTPUT_LIMIT` 与 `cancellable_filtered`（`0.3.5` 起为命名常量） |
| glob 方言：`*` 不跨 `/`、`\` 是转义 | `search.rs` `GlobBuilder::literal_separator(true).backslash_escape(true)`（47–51） |
| regex 方言与大小写 | `search.rs` `RegexBuilder`（62–66）：`regex` crate，未开 `case_insensitive` |
| `Shell` 的 `cmd /D /S /C` / `/bin/sh -c`、cwd、stdin 关闭 | `shell.rs` `build_command`（105–119）、`run_with_env_input`（164–171） |
| 每流 32 KiB、`[truncated: shown/total bytes]`、`exit_code` / `stdout` / `stderr` | `shell.rs` `MAX_STREAM_BYTES`（12）、`Output::format`（29–54） |
| 超时 100–60000 ms、默认 10000、超时结束进程树 | `shell.rs`（9–11）、`tools.rs` `execute_shell` |
| 非零退出码不记为失败 | `tools.rs` `execute_shell`：`Ok(output) => Outcome::Content`；[README](../README.md) Shell 一节 |
| `Subagent` ≤4 轮、摘要 ≤8 KiB、只读、独立上下文 | `subagent.rs` `BUDGET` / `SUMMARY_LIMIT`（8–9）、`tools.rs` `readonly_child`（`instructions: None`，只放行父允许的 `Read` / `Glob` / `Grep`） |

一条**核实后否决**的注意事项：原本想写"不要用 `Shell` 改写目标文件，否则后续 `Edit` 会因文件过期被拒"。核对 [README](../README.md) 授权表后发现 `--allow-shell` 与 `--allow-read` / `--share-project` / `--allow-edit` 互斥，Shell 模式下模型只看得到 `Shell`，这个场景不会发生。写进去反而是错的。

## 为什么不是别的做法

- **不扩系统提示**：系统提示是全局的；按工具放文案，文案与授权模式天然一致——Shell 模式下不该看到 `Edit` 的用法。
- **不在描述里复述安全护栏**：默认拒绝、六位确认码、审计日志是 harness 的事，模型只需知道"会有审批、被拒后怎么调整"。`Tool denied: repeated attempts …` 的升级规则（同工具同目标连续 3 次拒绝后直接拒绝）特意不写——那是护栏，不该成为模型的规划输入。
- **不做中英双语**：工具描述是协议的一部分，英文更省 token；回复语言由模型按用户语言适配（REL-01 的 R2 已验证中文回复）。
- **不动 MCP 工具的描述**：来自服务器，是第三方的契约。
- **预算上限写进测试而不是靠自觉**：单测钉住每条 ≤512 字节、七条合计 ≤3200 字节、必须单独提交的四条都含 `only tool call in the turn`、每个参数都有 `description`、文案里的超时 / 流上限 / 轮数 / 摘要上限跟随各模块常量。描述一旦膨胀或常量漂移，测试直接红。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/tools.rs` | 七条顶层描述与十条参数说明常量（全部 ASCII）；`DESCRIPTION_CAP` / `DESCRIPTIONS_CAP`（`#[cfg(test)]`）；`shell_timeout_description()` 从 `shell::MIN/MAX/DEFAULT_TIMEOUT_MS` 生成 | 69–98 |
| `src/tools.rs` | `schemas()` 引用常量并给每个参数加 `description`；结构不变 | 253 |
| `src/tools.rs` `tests` | `descriptions_are_capability_oriented_and_bounded`：结构、上限、短语、数字跟随常量；`every_offered_tool_and_parameter_carries_a_description`：六种授权模式下 `schemas()` 的线上形态 | 870、905 |
| `tests/edit.py` | `test_agent_edit_requires_fresh_read_after_apply`：钉住"应用后未重新 `Read` 的 `Edit` 被拒"——这是文案新公开的行为，此前没有测试 | 276 |

## 测试与验收

- Rust 单测 +2（88），Python +1（193）；全量 `scripts/verify.py` Debug/Release 通过，合计 **292**；`scripts/coverage.py` 门限通过（**7003/7572 = 92.49%**）；Release `rcc 0.3.2` 10,352,640 字节（9.87 MB）。
- 真实模型：`scripts/accept_real.py` 对第三方中转（One-API 兼容）端点（`gpt-6-astra`）**8/8 通过**；R4（两次 `Read` 后严格按 `a=颜色,b=颜色` 格式回答）实际回复 `a=蓝色,b=红色`，与 `0.3.0` 基线逐字相同，格式遵循不低于改前。R3 4.7 s、R4 7.5 s（`0.3.0` 为 11.5 s / 23.3 s，含网络波动，不归因于文案）。

## 已知边界

- **代价**：七条顶层描述从 542 B 增至 2844 B，参数说明新增 940 B。但授权模式互斥，七种工具从不同时出现，按模式算每个请求实际多带（`context.rs` `estimate`：ASCII 3 字节 ≈ 1 token）：只读项目模式（`Read` + `Glob` + `Grep`）+417 估算 token；再加 `Subagent` +626；改已有文件（`Read` + `Edit`）+345；`Shell` +222；只建新文件（`Write`）+97。最大一档占默认 65536 预算不到 1%。单测的上限（每条 ≤512 B、七条 ≤3200 B）防止继续增长。
- **数字同步已覆盖搜索/文件常量（`0.3.5`）**：超时、流上限、轮数、摘要上限由单测对照 `pub const`；`search.rs` 的 `GLOB_LIMIT`（200）/ `GREP_LIMIT`（100）/ `SNIPPET_CHARS`（200）/ `OUTPUT_LIMIT`（32000）与 `files.rs` 的 `LIMIT`（65536）已提成 `pub(crate)` 常量，并纳入 `descriptions_are_capability_oriented_and_bounded` 的数字跟随断言，见 [46 · 搜索并行化](46-search-parallel.md)。
- **真实模型只验了 8 例**：`accept_real.py` 证明新文案下协议仍通、R4 的两次 `Read` + 严格格式不变；它不测量"模型是否因此少走弯路"——那需要更长的真实任务与对照，当前没有。
