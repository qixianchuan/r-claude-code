# 45 · 工具描述能力化复核（L8）

日期：2026-12-31 · 版本：`0.3.2` · 基线：`29ea5d2`（`0.3.1`） · 平台：Windows x86_64 MSVC

对应需求：[43 · 工具描述能力化](../43-tool-descriptions.md)、[41 · 路线图](../41-roadmap.md) L8。

## 改前评审

- **范围**：`Registry::schemas()` 的七条顶层 `description` 与各参数 `description`，全部为文案；参数的 `type` / `enum` / `required` / `additionalProperties` 不动，`parse` / `batch` / `modify` 不动，`Cargo.toml` 依赖不动。版本 `0.3.2`。
- **背景**：系统提示只有一句话，工具描述是模型了解工作方式的唯一来源；现有描述是约束导向，只说"要审批、输出有界、单独提交"，不说何时用、怎么配合。Claude Code 的描述是能力导向。这是[40](../40-rust-advantage.md) 里 rcc 与核心下注之间最便宜的一处差距。
- **风险 1：每个请求多带 token**。决策：接受但封顶。改前估算"约 +900 token"是把七条加在一起算的，实现后按模式实测：授权模式互斥、七种工具从不同时出现，只读项目模式 +417 估算 token（加 `Subagent` +626）、改已有文件 +345、`Shell` +222、只建新文件 +97，最大一档不到默认预算的 1%。单测钉住每条 ≤512 B、七条合计 ≤3200 B。工具 schema 计入 `/context` 估算（`context.rs:226`），不是隐形开销。
- **风险 2：文案与真实行为不一致会误导模型**。决策：每条注意事项对照代码核实，核对表写进 [43](../43-tool-descriptions.md)；"应用后必须重新 `Read`"此前没有测试，新增 Python 用例钉住；"Shell 改写目标文件后 `Edit` 失效"经核实不成立（两种授权互斥），不写入。
- **风险 3：模型读到"批量"后把 `Edit` 混进批量**。决策：四条必须单独提交的描述统一写 `as the only tool call in the turn`，单测断言三条只读工具都不含该短语、其余四条都含。harness 本来就拒绝混批，文案只是提前告知。
- **风险 4：给 `properties` 加 `description` 破坏既有断言**。决策：只加键不改既有键。`tests/edit.py`、`network.py` 只断言工具名与 `file_path.enum`；Anthropic 侧 `parameters` 整体映射为 `input_schema`（`tests/providers.py:78`），参数说明随 JSON 原样透传。
- **风险 5：真实模型行为回退**。描述一改，模型行为就变，离线 mock 测不出。决策：L8 验收要求 `accept_real.py` 8/8 且 R4 格式遵循不低于改前；改前评审时真实 key 不在手，原定未跑不提交。所有者随后提供 key，提交前实跑 8/8，见改后复核。

## 改后复核

- `src/tools.rs`：
  - 描述常量（69–85）：七条顶层 `READ` … `SUBAGENT` 与十条参数说明 `READ_PATH` … `SUBAGENT_PROMPT`，全部 ASCII。`DESCRIPTION_CAP = 512` / `DESCRIPTIONS_CAP = 3200`（88–90）标 `#[cfg(test)]`：严格 clippy 在非测试构建里判它们 dead code，而它们本就只是守卫。`shell_timeout_description()`（92）用 `format!` 从 `shell::MIN_TIMEOUT_MS` / `MAX_TIMEOUT_MS` / `DEFAULT_TIMEOUT_MS` 生成，常量一改文案自动跟。
  - `schemas()`（253）：结构不变，只多出 `description` 键；只读三件的参数说明与顶层描述在同一个 `match` 里取出。`parse` / `batch`（453）/ `modify`（333）/ `read_batch`（536）未动。
  - `descriptions_are_capability_oriented_and_bounded`（870）：每条以句号结尾且 ≤512 B、七条合计 ≤3200 B；`only tool call in the turn` 恰好出现在 `Edit` / `Write` / `Shell` / `Subagent` 四条里、三条只读工具里没有；`SHELL` / `SUBAGENT` / 超时文案里的数字跟随 `shell::MAX_STREAM_BYTES`、`subagent::BUDGET`、`subagent::SUMMARY_LIMIT` 与三个超时常量。
  - `every_offered_tool_and_parameter_carries_a_description`（905）：用六组真实 CLI 参数构造 `Registry`（空、`--share-project`、`--allow-read` + `--allow-subagent`、`--allow-edit` 已有文件、`--allow-edit` 新文件、`--allow-shell`），遍历 `schemas()` 断言 `additionalProperties = false`、每个参数都有非空 `description`，并把这六种模式下看到的七个工具描述与常量逐一相等——文案改了而 `schemas()` 没跟上会在这里红。
- `tests/edit.py::test_agent_edit_requires_fresh_read_after_apply`（276）：`Read` → `Edit`（`Applied`）→ 未重新 `Read` 再 `Edit` → `Read the authorized file first`；磁盘只应用第一次，确认码只出现一次。文案新公开的行为从此有测试。
- **验证**：`cargo fmt`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/verify.py` Rust 单测 88（+2）+ 离线集成 11，Python Debug/Release 各 193（+1），合计 **292**；`python scripts/coverage.py` 门限通过（**7003/7572 = 92.49%**，`0.3.1` 为 92.41%）；Release `rcc 0.3.2` 10,352,640 字节（9.87 MB）。
- **尺寸实测**：顶层描述 2844 B（原 542 B），参数说明 940 B；按授权模式折合每个请求 +97（只建新文件）到 +626（只读 + `Subagent`）估算 token，改前风险 1 的估算已按此更正。
- **真实模型验收（提交前实跑）**：`python scripts/accept_real.py --env-file <临时文件>` 对 HyperAI（`gpt-6-astra`，OpenAI Chat Completions 兼容中转）**8/8 通过**——`doctor` 离线解析；`-p` 纯文本回 `蓝色`；`--allow-read` 单工具 4.7 s 回 `蓝色`；双工具 7.5 s 严格输出 `a=蓝色,b=红色`，与 `0.3.0` 基线逐字相同，即 R4 格式遵循不低于改前；`chat` 两问落盘 3 行、`--resume` 回忆 `甲乙`；错 key → `HTTP 401` 退出码 5 且诊断不含 key；不可达端点 → `RequestFailed` 退出码 5；`/usage` 记 `reported_tokens=4100 missing_requests=0`。key 从本机 `~/.codex/config.toml` 读入临时 env 文件，跑完即删；没有运行所有者的 Sub2API `.bat`。

## 非阻塞观察

1. **Release 二进制多约 68 KB**（10,284,544 → 10,352,640），远超字符串本身的约 4 KB。多出来的应是 `format!` 与 `serde_json::Value` 下标赋值的代码生成，没有逐项归因；约 0.7%，不值得为此改结构。
2. **数字同步只覆盖有名字的常量**。`search.rs` 的 200 / 100 / 200 / 32000 与 `files.rs` 的 `LIMIT` 是内联字面量或私有常量，文案靠 [43](../43-tool-descriptions.md) 的核对表同步。L11 重写搜索时顺手提成常量并纳入 `descriptions_are_capability_oriented_and_bounded`。
3. **`Read` 的描述在只读模式也提到 `Edit`**（`Edit requires a Read of its target`，约 45 B）。按授权模式拼文案会让 `READ` 不再是 `&'static str`，收益小，暂不做。
4. **真实模型只验了 8 例**。它证明新文案下协议仍通、R4 的两次 `Read` + 严格格式不变，证明不了"模型因此少走弯路"——那需要更长的真实任务与改前 / 改后对照，当前没有。R3 / R4 的耗时（4.7 s / 7.5 s，`0.3.0` 为 11.5 s / 23.3 s）含网络波动，不归因于文案。
5. 改前评审时差点写进一条不成立的注意事项（`Shell` 改写目标文件后 `Edit` 失效——两种授权互斥，场景不存在）。文案里的每条注意事项都对照了代码，但这类错误在别的批次同样可能发生：**公开一条行为前先找到执行它的那行代码和（必要时）一个测试**。

## 结论

**通过，可提交。** 逻辑、依赖、参数结构零改动；292 项测试与覆盖率门限全绿；每条文案有代码出处，新公开的"应用后必须重新 `Read`"有测试钉住；每请求增量不到默认预算的 1%；真实模型 8/8 且 R4 格式遵循与基线逐字一致。`search.rs` / `files.rs` 字面量提常量转 L11。
