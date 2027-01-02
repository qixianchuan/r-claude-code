# 97 · PreToolUse 改写链的输入衔接（HOOK-02）

日期：2027-01-02 · 版本：`0.3.56` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · HOOK-02](OPEN-ITEMS.md)。`0.2.15` 为 `PreToolUse` 引入同一工具参数改写 `updated_input`（见 [36](36-hook-input-rewrite.md)），`0.3.51` 为同一问题内全部 hook 引入共享总预算（见 [92](92-shared-hook-budget.md)）；本批补上多个匹配 `PreToolUse` hook 依次改写时，后一个 hook 接收前一步规范化输入的链式行为。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | 多个匹配的 `PreToolUse` hook 都输出 `updated_input` 时只有最后一个生效，每个 hook 的 stdin 事件与环境变量 `RCC_HOOK_PAYLOAD` 仍携带批次开始时的原始 `input` | 后一个 hook 的放行/阻断判断基于旧参数，看不到前一个 hook 已经把 `Read` 从 `a.txt` 改成 `b.txt`；多个改写互相覆盖，无法组成可审计的处理链 |
| 2 | 中间某个 `updated_input` 非法时，仍先把后续匹配 hook 全部跑完，等整条链返回后统一解析最终改写 | 后续 hook 在不合法或永远不会生效的输入上执行命令（可能带副作用），最后才整批阻断；错误定位也只剩最终值 |
| 3 | 若把 `updated_input` 原始 JSON 直接塞给下一个 hook 的 `input` 而不经过工具参数解析器与 `hook_input` 规范化 | 结构错误、超长字段、未知字段或非对象会流入后续 hook；不同工具的参数形态与最终执行形态不一致，hook 依据的输入和真正生效的调用脱节 |
| 4 | 为避免旧输入问题而把改写扩大到跨工具、跳过权限检查，或改成整批共享一份改写 | 会突破 `PreToolUse` 只能改写同一工具的边界，跳过授权/审计/审批，或把一次调用的改写错误扩散到同批其它调用 |

## 二、行为

1. **每个调用沿匹配顺序维护一份当前输入**。`Hooks::pre_tool_use_inner` 以调用原始的 `hook_input` 初始化 `let mut current = input.to_string();`；按配置顺序遍历当前工具匹配的 `PreToolUse` 条目，每次用 `pre_payloads(tool, &current)` 生成该 hook 的 stdin 事件 JSON 与环境变量 payload。因此每个 hook 看到的是此前已生效改写的规范化结果，而不是批次原始参数。
2. **一步一步改写，先解析再交给下一个 hook**。`main::ask` 为每个调用构造 `normalize` 回调：把 `updated_input` 序列化后，按原工具解析（`rcc::ToolInput::Mcp` 使用原完整 MCP 工具名 `name`，其它工具使用 `call.kind().name()`）调用 `tools::parse`；解析成功后再以 `hook_input(&Call { input, ..call.clone() })` 生成下一 hook 可见的规范化输入。`Hooks::pre_tool_use_chained` 只在该回调返回 `Ok` 后把 `current` 更新为结果，并保留最后一个 `updated_input` 作为最终改写。
3. **任一步非法立即失败闭合，后续 hook 不再运行**。解析失败时 `normalize` 返回 `"invalid updated_input"`，`pre_tool_use_inner` 通过 `?` 立即结束整条链；`main` 把当前调用记为 `blocked` 并停止处理后续调用。该调用结果为 `Hook blocked: invalid updated_input`，同批其它调用为既有的 `Hook blocked: batch skipped after another call's PreToolUse hook blocked: invalid updated_input`；全部不进入权限 `precheck`、审计、审批与执行，也不计入连续拒绝计数。
4. **最终生效调用仍是规范化后的同一工具**。整条链无阻断时，`main` 按原方式把收集到的最终 `updated_input` 逐个用 `tools::parse` 解析并写入 `effective` 批次的对应 `input`，保留原调用 `id` 与工具类型；随后权限规则、拒绝计数、审计、审批、执行、`PostToolUse` 与 `events.tool` 都针对 `effective` 调用。末尾的再次解析仍保留，作为与早先批次流程一致的防御性校验。
5. **权限边界与原语义不变**。改写只能修改同一工具的参数对象，不能切换工具类型或调用 ID；`Mcp` 只能改原 `mcp__server__tool` 的 arguments；模型历史仍保留模型原始发出的参数，工具结果来自改写后的调用；`PostToolUse` / `Stop` 的 `updated_input` 仍被忽略；`block` 即使附带 `updated_input` 也只阻断。
6. **预算、超时与输入上限不变**。每个 hook 仍按自身 `timeout_ms`（默认 5 s）运行，并计入同一问题内共享的 `total_timeout_ms` 预算；本批的回调在进程内完成，只做参数解析与事件输入规范化，不启动 hook 命令，也不额外扣减 hook 运行预算。stdin 事件字段、环境变量 payload、输出每流 32 KiB 与合并 4 MiB 上限均沿用既有规则。
7. **生产路径统一走链式入口，旧原始入口仅供测试**。`pre_tool_use` 与 `pre_tool_use_with_timeout` 改为 `#[cfg(test)]` 包装，内部向 `pre_tool_use_inner` 传入 `None`，保留旧的 last-wins、不规范化行为的既有单测；生产代码只调用 `pre_tool_use_chained` 并传入 `main` 的 `normalize` 回调。
8. **默认与单改写情形行为不变**。没有匹配 hook 或没有改写时，调用仍按原参数执行；只有一个有效改写时最终生效参数与之前相同。本批唯一变化是多个改写按顺序链式传递：后执行的 hook 看到前序已规范化输入，中间非法改写立即阻断，而不是等全部 hook 执行完才失败。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` | 通过，无格式差异 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过；首次全量门禁曾因 `src/hooks.rs:226` 的 `Option<&mut dyn FnMut(...)>` 触发 `very complex type used. Consider factoring parts into `type` definitions`，引入 `RewriteNormalizer` 类型别名后通过 |
| `cargo test --locked` | 通过：**158 个单测 + 11 个离线集成 = 169**（0.3.55 为 157 + 11 = 168；新增 1 个 hooks 单测 `pre_chained_rewrites_feed_the_normalized_input_to_later_hooks`） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 256 tests in 38.887s`、Release `Ran 256 tests in 37.922s`，均 `OK`（12 个 Python 文件，0.3.55 为 255 项；`tests/hooks.py` 新增 1 项） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 **11298/12088 = 93.46%**（门限 85%；0.3.55 为 11216/12001 = 93.46%），coverage 轮 Python `Ran 256 tests in 46.464s` |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.56`；`target/release/rcc.exe` **10,796,544 字节（10.30 MiB）**（0.3.55 为 10,842,624 字节 / 10.34 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses（版本头随 0.3.56 重新生成） |
| 链接检查 | checked 1581 local links/anchors in 206 files; broken: 0 |
| 定向用例 | 新单测通过；`python tests/hooks.py` 的链式、改写与非法改写 3 项 `Ran 3 tests in 2.790s` `OK` |
| 修前失败样本 | 0.3.55 基线 `cbf4ec3` 分离工作树构建 debug 二进制运行新 e2e：`Ran 1 test in 2.299s`、`FAILED (failures=1)`、`AssertionError: 'Hook blocked: stale input' != 'BBB'`（`tests/hooks.py:196`）；0.3.56 通过 |

## 四、为什么不是别的做法

- **链式传递规范化输入，而不是继续 last-wins**：后一个 hook 可能正是依据目标路径做安全放行或阻断的策略；让它看到原始 `a.txt` 而最终执行 `b.txt`，会让 hook 判断与实际调用不一致。链式传递让每个 hook 都在“若此刻停止改写、最终就会执行的参数”上判断；同时最后一步有效改写仍然生效，保留原有组合能力。
- **每一步立即用 `tools::parse` 校验并转成 `hook_input`，而不是直接转发原始 JSON**：`tools::parse` 是工具参数边界的唯一权威，包含字段类型、长度、字符、未知字段（如 `Subagent` 的严格解析）等规则；`hook_input` 则把结构化参数转为后续 hook 一直使用的文本形态（如 `Read`/`Edit`/`Write` 的路径、`Shell` 的命令、`Subagent` 的 prompt、`Mcp` 的 `name arguments`）。若跳过这一步，后续 hook 既要猜测未校验 JSON，又可能与最终生效调用的表示不一致。
- **解析失败立即失败闭合，而不是等链结束只报最终值**：在第一个非法改写处返回错误可以阻止后续 hook 在不可生效的参数上启动外部命令，减少副作用并让失败位置明确；沿用既有 `Hook blocked: invalid updated_input` 与整批 `batch skipped` 文案，调用方和测试口径不变。
- **保留末尾的最终 `tools::parse` 防御校验，而不是删掉旧逻辑**：链式入口已经逐步校验，但末尾解析能保证写入 `effective` 的始终是同一解析器接受的结果；它复用了既有整批收集与阻断路径，新增成本有限，也避免未来更换调用方时绕过校验。
- **由 `main::ask` 注入 `normalize` 回调，而不是让 `hooks.rs` 依赖 `tools::parse`**：`hooks.rs` 只负责配置、进程、事件 payload 与顺序，不引入工具 schema 依赖；解析与 `hook_input` 留在 `main` 既有的执行闭包里。回调允许单测用简单映射验证链式传递，也避免循环依赖。
- **保留测试专用的原始入口，而不是强行改写全部旧单测**：`pre_tool_use` 与 `pre_tool_use_with_timeout` 目前在测试中验证 last-wins 原始输出与 timeout 行为；用 `#[cfg(test)]` 包装保留回归覆盖，同时让生产路径只有一个明确的链式入口，避免误调用未链式版本。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/hooks.rs` | `type RewriteNormalizer<'a> = &'a mut dyn FnMut(&serde_json::Value) -> Result<String, String>;`；`Hooks::pre_tool_use_chained` 构造 `Some(normalize)` 调用内部实现；`pre_tool_use_inner` 维护 `current`、用 `pre_payloads(tool, &current)` 生成事件并在 `decision_outcome` 返回改写时调用回调更新 `current`；`pre_tool_use` / `pre_tool_use_with_timeout` 为 `#[cfg(test)]` 原始包装；单测 `pre_chained_rewrites_feed_the_normalized_input_to_later_hooks` |
| `src/main.rs` | 每个工具调用的 `normalize` 闭包（序列化 `updated_input`、按原工具 `tools::parse`、映射为 `hook_input`、失败返回 `invalid updated_input`）；调用 `registry.hooks.pre_tool_use_chained(..., &mut normalize)`；既有 `blocked` 处理、最终 `effective` 重解析与 `Hook blocked:` 文案保持不变 |
| `tests/hooks.py` | 新增 `test_pre_rewrites_chain_the_normalized_input_to_later_hooks`：第一个 hook 把 `Read a.txt` 改写为 `b.txt`，第二个 Python hook 读取 stdin 事件并写入 `hook_seen.json`、仅当 `input == "b.txt"` 时放行；断言最终结果 `BBB`、请求不含 `AAA`、`hook_seen.json` 为 `{"event":"PreToolUse","tool":"Read","input":"b.txt"}` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.55` → `0.3.56` |
| `THIRD-PARTY.md` | 由 `python scripts/third_party.py` 重新生成版本头，`--check` 通过 |

## 六、验收条件

- 两个匹配同一工具的 `PreToolUse` hook：前者输出合法 `updated_input` 后，后者收到的 stdin 事件 JSON 与 `RCC_HOOK_PAYLOAD` 都反映前一步的规范化输入；后者据此放行时，最终工具结果来自最后生效的改写。
- 每个中间改写都按原工具解析并规范化；非法中间改写立即返回 `invalid updated_input`，其后的 hook 不运行，当前调用结果 `Hook blocked: invalid updated_input`，同批其它调用 `batch skipped`，不进入权限/审计/审批/执行、不计拒绝计数。
- 单个有效改写或无改写时，最终 `effective` 调用、权限检查、审批与结果与 0.3.55 一致；多改写时最后一步有效改写仍是最终参数，但后一个 hook 不再看到原始输入。
- 改写只能修改同一工具参数，不能换工具或调用 ID；`PostToolUse` / `Stop` 忽略 `updated_input`；`block` 优先阻断且不更新当前输入。
- 模型历史保留原始参数；每个 hook 的 stdin/env 输出、每流 32 KiB、合并 4 MiB、单 hook 超时与共享总预算语义不变。
- 全量门禁通过：Rust **158 单测 + 11 离线集成 = 169**、Python **256**（12 个文件）、合计 **425** 项测试；LLVM 行覆盖 **93.46%**（11298/12088）；Release `rcc 0.3.56`（10,796,544 字节 / 10.30 MiB）；第三方许可证清单与链接检查通过。

## 七、已知边界

- 链式语义只作用于单个调用的匹配 `PreToolUse` hook 序列；同批多个调用仍各自从自己的原始 `hook_input` 开始，互不传递改写，也不会跨调用合并。
- 失败发生在第 n 个 hook 时，前 n-1 个 hook 已经执行且其外部副作用无法撤销；本批只保证第 n 步不合法时第 n+1 及之后不再运行、工具不执行。
- 多个改写没有冲突检测或合并诊断：按配置顺序依次生效，后面的有效改写可以覆盖前面的；唯一新增的是中间非法改写提前失败。
- 中间规范化使用 `tools::parse` 与 `hook_input`，因此后续 hook 看到的是规范化文本（例如 `Subagent` 只显示 prompt，描述标签不进入 hook 输入；`Mcp` 为 `name arguments`），不是上一个 hook 输出 JSON 的逐字拷贝；`updated_input` 必须满足原工具的严格参数解析规则。
- `pre_tool_use` / `pre_tool_use_with_timeout` 的原始 last-wins 入口在非测试构建中不存在；后续若新增调用方必须使用 `pre_tool_use_chained` 并提供规范化回调，否则不会得到链式语义。
- 本批未新增异步 hooks、额外事件、跨用户问题/跨批任务总预算、UI 开关或冲突拒绝选项；这些仍保留在 [OPEN-ITEMS](OPEN-ITEMS.md) 的 HOOK-02 中。
- Linux/macOS 未在本机重新构建，结论限定为 Windows 11 x86_64 MSVC 本地实测；全部测试使用离线脚本与回环合成服务，未调用真实模型。
