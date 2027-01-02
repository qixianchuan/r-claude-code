# 102 · PreToolUse 改写链输入衔接复核

日期：2027-01-02 · 版本：`0.3.56` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · HOOK-02](../OPEN-ITEMS.md) · 设计稿：[97 · PreToolUse 改写链的输入衔接](../97-chained-hook-input.md)

## 一、范围

- 目标：让多个匹配的 `PreToolUse` hook 在同一次调用中按顺序看到前一步改写后的规范化输入；每个 `updated_input` 在交给下一个 hook 前先按原工具解析校验，非法立即失败闭合，不再等所有 hook 执行完才校验最终改写；不改权限边界、预算、模型历史或 hook 协议中的其它事件。
- 基线：`master` `cbf4ec3`（`0.3.55`）；开发分支 `feat/0.3.56`。
- 生产改动：`src/hooks.rs`（新增 `RewriteNormalizer`、`pre_tool_use_chained` 与内部 `pre_tool_use_inner`；`pre_tool_use` / `pre_tool_use_with_timeout` 改为 `#[cfg(test)]`）、`src/main.rs`（为每个调用构造解析并规范化 `updated_input` 的 `normalize` 回调，调用 `pre_tool_use_chained`）。
- 测试改动：`src/hooks.rs` 新增 1 个单测 `pre_chained_rewrites_feed_the_normalized_input_to_later_hooks`；`tests/hooks.py` 新增 1 个端到端用例 `test_pre_rewrites_chain_the_normalized_input_to_later_hooks`。
- 文档改动：新增 `docs/97-chained-hook-input.md` 与本复核；同步 `docs/36-hook-input-rewrite.md`、`docs/32-hooks-stdin-timeout.md`、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md` 与重新生成的 `THIRD-PARTY.md`。
- 本批规模：Rust 单测 157 → **158**（+1）+ 离线集成 11，Python 255 → **256**（+1，12 个文件），合计 423 → **425**。

## 二、修前失败样本

在 `0.3.56` 代码合入前，用 `0.3.55` 基线 `cbf4ec3` 创建干净的分离工作树 `C:/Users/ASUS/Desktop/code/rcc-red-056` 与独立 `CARGO_TARGET_DIR` 构建 debug `rcc`，运行新增 e2e `Hooks.test_pre_rewrites_chain_the_normalized_input_to_later_hooks`：

- 结果：`Ran 1 test in 2.299s`，`FAILED (failures=1)`。
- 错误：`AssertionError: 'Hook blocked: stale input' != 'BBB'`，发生在 `tests/hooks.py:196` 的最终结果断言。
- 现象：第一个 hook 把 `Read a.txt` 改写为 `b.txt`，但 0.3.55 的第二个 hook 仍收到原始 `a.txt` 事件，按其只放行 `b.txt` 的规则返回 `block stale input`；整批工具结果为 `Hook blocked: stale input`，并未返回 `b.txt` 的内容 `BBB`。同一用例在 `0.3.56` 代码上通过。

渲染后样本：`AssertionError: 'Hook blocked: stale input' != 'BBB'`（`tests/hooks.py:196`）。

## 三、风险与决策

1. **后一个 hook 看到过期输入导致误判**：`pre_tool_use_inner` 维护 `current`，从调用原始 `hook_input` 开始，每次 `decision_outcome` 得出改写后先调用 `normalize` 更新 `current`，下一轮用 `pre_payloads(tool, &current)` 生成 stdin 与环境变量 payload。因此第二个 hook 判断的是已经被前序改写过的规范化参数。端到端用例用“第二个 hook 只允许 `b.txt`，否则 block stale input”直接钉死该行为。
2. **中间非法改写进入后续 hook 或最终执行**：`normalize` 在每个改写处立即用 `tools::parse` 解析；失败返回 `invalid updated_input`，`pre_tool_use_inner` 的 `?` 立刻终止整条链，`main` 把该调用记为 `blocked` 并跳过同批其它调用。后续 hook 不再启动，调用不进入权限/审计/审批/执行，也不计连续拒绝；既有 `Hook blocked: invalid updated_input` 与 `batch skipped after another call's PreToolUse hook blocked: invalid updated_input` 文案保持不变。
3. **改写切换工具或伪造 MCP 工具名**：`normalize` 闭包与最终重解析都按原调用决定解析器：`rcc::ToolInput::Mcp` 使用原完整 `name`，其它工具使用 `call.kind().name()`；`tools::parse` 只接受该工具的参数对象，不能改工具类型或调用 ID。`Call { input, ..call.clone() }` 保留原 ID/类型，只替换参数。
4. **原始 JSON 与最终生效参数表示不一致**：回调不把原始 `updated_input` 直接交给下一个 hook，而是先经 `tools::parse`，再经 `hook_input` 生成与其它 hook 事件一致的文本（如 `Read`/`Edit`/`Write` 路径、`Shell` 命令、`Subagent` prompt、`Mcp` 的 `name arguments`）。因此后续 hook 依据的是规范化后的调用视图，且严格参数规则（长度、字符、未知字段等）在每步就生效。
5. **单测依赖或误用旧 last-wins 入口**：`pre_tool_use` 与 `pre_tool_use_with_timeout` 改为 `#[cfg(test)]`，内部以 `normalize = None` 调用 `pre_tool_use_inner`，保留既有原始行为的单测覆盖；生产只通过 `pre_tool_use_chained` 调用并强制提供规范化回调，避免新增调用方误走无规范化路径。
6. **失败闭合与阻断优先于改写**：`block`、非零退出、超时、启动失败、输出超限、无效 JSON 均沿用原有 `?`/错误路径提前结束；只有成功的 `decision_outcome` 产生 `Some(value)` 时才调用 `normalize` 并记录改写，因此 `block` 附带 `updated_input` 不会更新 `current`。`PostToolUse`/`Stop` 继续不读取改写值。
7. **预算与超时不被新增回调改变**：回调在 hook 进程退出后、下一次启动前的当前线程执行，只做 JSON 序列化、`tools::parse` 与 `hook_input` 映射，不调用 shell，不读写共享预算；单 hook 超时、同一问题内共享 `total_timeout_ms`、输出 32 KiB / 4 MiB 上限和 stdin/env 截断规则均未改动。
8. **最终 `effective` 批次的重复解析仍保留**：链式回调已逐步保证合法性，但 `main` 在无阻断后仍按旧流程把收集到的最终 `updated_input` 逐个解析并写入 `effective`；这作为防御性校验和与旧流程一致的整批失败处理保留，成本有限。一旦发现不一致仍以 `invalid updated_input` 阻断整批。

## 四、实现期修正

- **Clippy 失败并修正**：首次全量门禁中 `cargo clippy --locked --all-targets -- -D warnings` 以 101 退出，错误为 `very complex type used. Consider factoring parts into `type` definitions`，位置 `src/hooks.rs:226` 的 `Option<&mut dyn FnMut(&serde_json::Value) -> Result<String, String>>`。新增类型别名 `type RewriteNormalizer<'a> = &'a mut dyn FnMut(&serde_json::Value) -> Result<String, String>;` 后通过；首次 `scripts/verify.py` 的 clippy 阶段随之退出 1，修正后重跑全部六项门禁均通过。
- **生产逻辑无需修正**：链式传递、逐步解析与失败闭合在专项单测和 e2e 中首次实现后即通过，无行为缺口需要回改；相对 `0.3.55` 的失败仅来自旧版未实现本功能（见“修前失败样本”），不是修后回归。
- **测试注意事项**：PowerShell 直接 `*>` 重定向门禁日志会写出 UTF-16，`tools.read` 不能按文本读取；后续将日志转为 UTF-8 或经 PowerShell 过滤后再查看，未影响重跑结果。
- **生成文件与清理**：`THIRD-PARTY.md` 用 `python scripts/third_party.py` 重新生成并通过 `--check`；红灯用分离工作树 `rcc-red-056` 与独立目标目录已删除，无残留；主工作树未混入基线构建产物。当前工作区只保留本批版本/源码/测试/文档改动。

## 五、结果

| 检查 | 结果 |
|---|---|
| `cargo fmt --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：158 单测 + 11 离线集成 = **169** |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 256 tests in 38.887s`、Release `Ran 256 tests in 37.922s`，均 `OK`；Rust 门禁与 12 文件 Python 全通过 |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；**11298/12088 = 93.46%**（门限 85.0%；0.3.55 为 11216/12001 = 93.46%，+82 覆盖行 / +87 可计行）；coverage 轮 Python `Ran 256 tests in 46.464s` `OK` |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` = `rcc 0.3.56`；`rcc.exe` **10,796,544 字节（10.30 MiB）**（0.3.55 10,842,624 字节 / 10.34 MiB，−46,080 字节） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses |
| 链接检查 | checked 1581 local links/anchors in 206 files; broken: 0 |
| 修前失败样本 | `Ran 1 test in 2.299s`，`FAILED (failures=1)`，`AssertionError: 'Hook blocked: stale input' != 'BBB'`（`tests/hooks.py:196`）；0.3.56 通过 |
| 定向用例 | 新单测通过；`python tests/hooks.py` 3 项 `Ran 3 tests in 2.790s` `OK` |
| 本批测试账 | Rust 158 + 11 + Python 256 = **425**（0.3.55 为 423） |

## 六、未实测与边界

- 链式传递只覆盖单个调用的 `PreToolUse` hook 序列，同批多个调用各自独立从原始输入起步，不共享或交叉改写；跨调用/跨批改写不在本批范围。
- 某个 hook 失败时，它之前的 hook 进程已经执行，外部副作用无法回滚；本批只保证失败步骤及其后匹配 hook 不再运行、工具不执行。多个改写仍无冲突检测或合并告警，后一个有效改写可以覆盖前一个，最后一个有效改写生效。
- 中间规范化后的输入是 `tools::parse` 解析后经 `hook_input` 生成的文本，不是上一个 hook 的原始 JSON：例如 `Subagent` 只显示 prompt，`Mcp` 为 `name arguments`；严格参数规则会在每一步应用，字段可能被规范化或拒绝。
- `pre_tool_use` 与 `pre_tool_use_with_timeout` 只在测试构建中存在，保留旧的 last-wins 无规范化语义；生产路径只允许通过 `pre_tool_use_chained` 传入回调。后续新增调用方若直接绕过回调不会获得链式行为。
- 未用真实模型验证；全部端到端使用回环合成模型服务与脚本化工具调用，符合本仓库离线验收口径。Linux/macOS 未在本地复跑，仅依赖跨平台 Rust 代码与 CI 配置；本批结论限定为 Windows 11 x86_64 MSVC 本地实测。
- 仅验证中间合法改写链与链式失败闭合；异步 hooks、额外事件、跨用户问题/跨批任务总预算、UI 开关与冲突拒绝选项仍不在本批范围，继续保留在 `HOOK-02`。
