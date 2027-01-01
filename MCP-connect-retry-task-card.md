# 任务卡 · MCP 连接超时缺少重试

| 项 | 内容 |
|---|---|
| 卡号 | MCP-RETRY-01（归属 `docs/OPEN-ITEMS.md` 的 MCP-02 剩余项） |
| 仓库 | `r-claude-code`（Rust edition 2024，版本基线 `0.3.30`） |
| 类型 | 可靠性补强（缺陷修复），非新功能 |
| 优先级 | P1 |
| 状态 | 待开发 |
| 事实来源 | [docs/OPEN-ITEMS.md](file:///workspace/r-claude-code-3t488fgd/docs/OPEN-ITEMS.md) MCP-02 行、[docs/28-mcp-stdio.md](file:///workspace/r-claude-code-3t488fgd/docs/28-mcp-stdio.md)、[docs/64-mcp-stderr-timeout.md](file:///workspace/r-claude-code-3t488fgd/docs/64-mcp-stderr-timeout.md) |

---

## 1. 现状（已读代码确认）

`src/mcp/mod.rs` 中所有 stdio 路径都是「每次操作新起一个子进程 → 握手 → `tools/list` → 可选 `tools/call` → `close`」，**握手与 `tools/list` 只有一次机会，超时即失败，没有任何重试**：

| 入口 | 连接代码 | 超时结果 |
|---|---|---|
| `rcc mcp status/list/schema/call` | [`perform_stdio`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L520-L559) → [`request`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L208-L218) | `Error::Timeout`，退出码 5，文本 `MCP request timed out` |
| Agent 启动注册（`--mcp-config`） | [`Bridge::load`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L597-L638) → [`list_stdio`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L704-L736) | 启动失败，退出码 2，消息 `MCP request timed out` |
| Agent 工具调用 `mcp__*` / `rcc mcp call` | [`call_stdio`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L758-L829) | 握手/列表超时 → `CallFailure::Timeout` → `Outcome::Failed("MCP request timed out")` |

关键事实：

1. [`request()`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L208-L218) 是握手/列表/调用/关闭共用的单次 `tokio::time::timeout` + Ctrl+C 选择器，`Duration::from_millis(ms)` 每次只等一轮。
2. [`list_tools()`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L220-L251) 只做校验与分页拉取，不含重试。
3. `run_action()` 在 [`src/mcp/mod.rs#L294`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L294) 才触发审批，且审批在 `tools/list` **之后**——这决定了「重试单位」不能包含审批，否则会重复确认。
4. 配置结构 `#[serde(deny_unknown_fields)]`（[`src/mcp/mod.rs#L62-L67`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L62-L67)），`timeout_ms` 限 10..=30000（[L165-L170](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L165-L170)）。**新增配置字段等于改配置格式，本卡禁止。**
5. 每次操作独立子进程、无连接复用（`OPEN-ITEMS.md` MCP-02 明确记录），因此「重试」只能是「重新拉一个子进程再握手」，不能复用上一次的传输。
6. `memory` 传输走 [`mock::transport`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mock.rs#L6) + `perform()`，是进程内演示/测试端点，用 `delay_ms` 人工注入延迟（[`examples/mcp-memory.json`](file:///workspace/r-claude-code-3t488fgd/examples/mcp-memory.json)），没有真实冷启动抖动。

**真实痛点**：真实 stdio 服务器（Node / Python）首次 `server/discover` 常因冷启动、依赖导入而超过 `timeout_ms`，一次超时即让整轮 Agent 启动失败或工具调用失败；对短超时配置（如 250–1000 ms）尤其明显。

---

## 2. 目标

在 **不改配置格式、不改退出码与错误文本、不重放 `tools/call`** 的前提下，为 stdio 的**连接建立阶段（握手 + `tools/list`）**增加「最多再试一次」的有界重试，并补上可被测试断言的日志，使瞬时握手超时可自愈、永久超时仍快速失败。

可判定表述：同一个 `timeout_ms` 配置下，若第一次握手超时而第二次在同一 `timeout_ms` 内成功，则命令/工具调用成功返回（退出码 0），stdout 内容与无重试时一致；若两次都超时，结果与当前单次超时**完全一致**（退出码、错误文本、`MCP stderr:` 规则），仅多出本卡规定的日志行。

## 3. 非目标（本卡不做）

- 不做连接复用 / 连接池 / 常驻子进程（属 MCP-02 扩展前设计）。
- 不重试 `tools/call`（有副作用，重放会产生重复执行）。
- 不对 `memory` 传输加重试。
- 不引入 HTTP/SSE 传输、退避算法、抖动、可配置重试次数、环境变量开关。
- 不做超时时间的自适应调整（仍严格用 `timeout_ms`）。
- 不解决「服务器永久挂起」——重试只覆盖瞬时抖动，第二次仍按 `timeout_ms` 失败。

---

## 4. 行为合同（开发照此实现，审查照此核对）

| 项 | 规定 |
|---|---|
| 适用传输 | 仅 `transport: "stdio"`。`memory` 保持单次尝试。 |
| 重试单位 | 一次尝试 = **启动子进程 + 握手（`server/discover` 或 `initialize`）+ `tools/list`**（含分页）。连接关闭不在重试范围内。 |
| 总尝试次数 | **2 次**（首次 + 1 次重试）。模块内私有常量固定，不读配置、不读环境变量。 |
| 重试条件 | 仅当该次尝试以 `Error::Timeout` / `CallFailure::Timeout` 结束。`Protocol`、`Config`、`Usage`、`Declined`、`Cancelled` 一律不重试。 |
| 审批 | 审批次数不变：`rcc mcp call` 每次调用仍恰好 1 次 `Confirm`；Agent `mcp__*` 仍每次调用 1 次审批。重试不得重放审批、不得在重试前提前审批。 |
| `tools/call` | 任意路径下最多发送 1 次；握手/列表超时后重试成功时，才发送那一次 `tools/call`。 |
| 重试间隔 | 0 ms（不 sleep）。重试前必须完成上一次尝试的子进程清理。 |
| 时间上界 | 单次操作最坏耗时 ≤ `2 × timeout_ms` + 2 ×（子进程 200 ms 退出等待 + ≤300 ms stderr 收集）。不得出现无界等待。 |
| 子进程清理 | 每次失败尝试都必须回收其子进程（等待 200 ms 后 `kill_child`），不允许两次尝试的进程同时存活，不允许僵尸残留。 |
| stderr 诊断 | 沿用 [`StderrCapture`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L371-L414) 与既有触发条件；**每次操作最多输出 1 行 `MCP stderr:`，内容只取最后一次尝试的捕获**，不得拼接两次。失败尝试的 stderr 在成功重试后丢弃。 |
| 结果语义 | 成功结果的文本、16 KiB 截断（`[mcp result truncated to 16 KiB]`）、`isError` → 失败映射、`notifications/cancelled` 均不变。 |
| 最终失败 | 与当前一致：CLI `status/list/schema` 退出码 5 + `MCP request timed out`；`call` 与 Agent 工具为 `MCP request timed out`；`--mcp-config` 装载失败退出码 2 且消息仍为 `MCP request timed out`。 |
| 成功路径静默 | 未发生超时（含首次即成功）时，stderr 不新增任何行。 |

### 日志合同（「补日志」的精确文本）

三条，全部写 stderr，单行、纯 ASCII、只含服务器名（`name` 已受 `[a-z0-9-]{1,24}` 约束），**不得包含 command / args / cwd / 绝对路径 / 参数内容**：

| 时机 | 文本 |
|---|---|
| 第 1 次尝试超时、即将开始第 2 次 | `MCP connect retry 1/1: <server> timed out` |
| 重试后连接成功（仅在确实发生过重试时） | `MCP connect recovered: <server> attempt 2/2` |
| 第 2 次也超时，即将返回超时错误 | `MCP connect failed: <server> after 2 attempts` |

`<server>` 用配置中的 `name` 原值。三条之外的诊断一律不新增。

---

## 5. 改动范围

### 允许改动（白名单）

| 文件 | 内容 |
|---|---|
| [`src/mcp/mod.rs`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs) | **唯一生产代码文件**。新增重试常量与「连接 + 列表」重试封装；`list_stdio` / `perform_stdio` / `call_stdio` 改为走该封装；新增单元测试。 |
| [`tests/mcp_stdio.py`](file:///workspace/r-claude-code-3t488fgd/tests/mcp_stdio.py) | 新增假服务器模式与 3 项端到端测试；强化既有超时用例断言。 |
| [`tests/mcp.py`](file:///workspace/r-claude-code-3t488fgd/tests/mcp.py) | 仅允许在 `test_timeout` 内**新增断言**（锁定 memory 不重试），不得改动其他用例。 |

如需新增 Rust 单测载体，只能放在既有 `#[cfg(test)] mod tests`（[`src/mcp/mod.rs#L904-L1047`](file:///workspace/r-claude-code-3t488fgd/src/mcp/mod.rs#L904-L1047)）内，不新建测试文件。

### 参考实现路径（仅供参考；等价实现亦可，但 §4 合同必须成立）

1. 新增私有常量 `CONNECT_ATTEMPTS: usize = 2` 与判定函数 `fn retryable(error: &Error) -> bool { matches!(error, Error::Timeout) }`。
2. 抽出 `async fn connect_stdio(server, timeout) -> Result<(Child, JoinHandle<StderrCapture>, RunningService<..>, Vec<Tool>)>`：循环 `1..=CONNECT_ATTEMPTS`，每轮 `spawn_stdio` → `request(timeout, …serve_with_lifecycle…)` → `list_tools`；捕获 `Error::Timeout` 时打印重试日志、`finish_stdio` 清理本轮子进程，进入下一轮；其他错误直接返回。
3. 三个入口改为调用它：`list_stdio` = 连接 + close + 收尾；`call_stdio` = 连接 → 单次 `tools/call` → close + 收尾；`perform_stdio` = 连接 → 复用已取到的工具列表执行 `run_action`。
4. `run_action` 的「先列表再审批再调用」顺序不变；为让审批不被重放，`run_action` 需要接收已列出的 `tools`（签名可改，调用方仅上述两处 + memory 的 `perform`）。
5. `close` 阶段不重试，失败处理保持现状。

### 禁止改动

见 §10。

---

## 6. 验收标准（逐条可测）

- **AC-1 重试存在且仅有 2 次尝试**：stdio 握手超时后最多再尝试 1 次；不存在第 3 次尝试（假服务器日志的进程启动计数恰为 2）。
- **AC-2 调用不重放**：`tools/call` 在任意路径最多发送 1 次；`rcc mcp call` 的 `Confirm` 恰好 1 次。
- **AC-3 仅超时重试**：`Protocol` / `Config` / `Usage` / `Declined` / `Cancelled` 不触发重试；握手期间 Ctrl+C 返回 130 且无第二次尝试、无 `MCP connect retry` 行。
- **AC-4 失败语义不变**：两次都超时时，CLI 退出码 5、stdout 为空、stderr 含 `MCP request timed out`；`--mcp-config` 装载失败仍退出 2 且消息为 `MCP request timed out`。
- **AC-5 时间上界**：最坏耗时 ≤ `2×timeout_ms` + 2×(200 ms + 300 ms)；`timeout_ms=250` 的两轮失败用例应在 2 s 内结束。
- **AC-6 子进程与 stderr 隔离**：失败轮次的子进程被回收；`MCP stderr:` 每次操作最多 1 行且只含最后一次尝试的内容；成功重试后不输出 `MCP stderr:`。
- **AC-7 成功路径静默**：首次即成功时 stderr 无新增行（既有 `MCP stderr:` 规则不变）。
- **AC-8 日志文本精确**：§4 三条文本逐字节匹配，顺序为 retry → recovered / failed；不含 command / args / 路径。
- **AC-9 配置面零变化**：无新增配置字段、无环境变量、`deny_unknown_fields` 与 `timeout_ms` 区间不变；`examples/mcp-memory.json` 与既有 stdio 配置可直接使用。
- **AC-10 memory 传输零变化**：`tests/mcp.py::test_timeout`（`delay_ms=600`、`timeout=50`）仍退出 5 且**不含** `MCP connect retry`；`test_default` 的 `tools/list` 方法计数仍为 2。
- **AC-11 测试增量达标**：Rust 单测 ≥ +1（118 → ≥119）、Python ≥ +3（225 → ≥228），且既有 MCP 用例全部回归通过。
- **AC-12 门禁全绿**：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`python scripts/verify.py`、`python scripts/coverage.py` 全部通过。

---

## 7. 验证方式（可直接执行）

### 7.1 必跑门禁（与仓库既有口径一致，见 [`scripts/verify.py`](file:///workspace/r-claude-code-3t488fgd/scripts/verify.py)）

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python scripts/verify.py     # fmt + clippy + cargo test + Debug/Release 构建 + Python discover ×2
python scripts/coverage.py   # LLVM 行覆盖，RCC_MIN_LINES 默认 85
```

- 基线（`0.3.30`，见 [docs/71](file:///workspace/r-claude-code-3t488fgd/docs/71-linux-sandbox-tmpdir.md)）：Rust **118 单测 + 11 离线集成**、Python **225**、`verify.py` 合计 **354**；行覆盖 **92.50%（Windows）/ 92.38%（Linux）**。
- 本卡后：Rust ≥119、Python ≥228，合计 ≥356；行覆盖不得低于 **85%**（门禁值），且相对基线不得下降超过 0.5 个百分点。

### 7.2 新增测试（测试工程师按此补，命名与位置固定）

`tests/mcp_stdio.py`：给 `FAKE` 假服务器加两个模式（复用现有 `LOG` 追加写约定）：

- `hang_handshake`：进程启动即向 `LOG` 追加 `start`、向 stderr 写 `hang-marker`，然后**永不响应** `server/discover`/`initialize`。
- `flaky_handshake`：启动即追加 `start`；若 `LOG` 中此前没有 `start` 行则写 `hang-marker` 后挂起，否则正常服务。

新增 3 项：

1. `test_stdio_connect_timeout_retries_once_then_fails`（`hang_handshake`、`timeout=250`、`mcp --config CFG status`）：退出码 5、stdout 为空；stderr 含 `MCP request timed out`、`MCP connect retry 1/1: demo timed out`、`MCP connect failed: demo after 2 attempts`，`MCP stderr:` 恰 1 行且含 `hang-marker`；`LOG` 中 `start` 恰 2 行。
2. `test_stdio_connect_retry_recovers`（`flaky_handshake`、`mcp --config CFG list`）：退出码 0、stdout 含 `demo.echo`；stderr 含 `MCP connect retry 1/1: demo timed out` 与 `MCP connect recovered: demo attempt 2/2`，且**不含** `MCP stderr:`；`LOG` 中 `start` 恰 2 行。
3. `test_agent_mcp_connect_retry_does_not_duplicate_tool_call`（`flaky_handshake` + `--rules` 允许 `mcp__demo__echo` + `-p`）：stdout 为 `done\n`；`LOG` 中 `start` 恰 3 行（启动注册重试 2 次 + 调用 1 次）、`call:echo` 恰 1 行；stderr 恰 1 行 `MCP connect retry`。

强化既有用例（不改断言原意，只加不删）：

- `test_agent_mcp_timeout_delivers_cancel_notification`：加 `self.assertEqual(self.log_text().count('call:slow'), 1)`（调用超时不得重放）与 `assertNotIn('MCP connect retry', err)`（调用阶段不重试）。
- `tests/mcp.py::test_timeout`：加 `assertNotIn('MCP connect retry', err)`。

`src/mcp/mod.rs` 单测（≥1 项）：`connect_retry_contract` —— `retryable(&Error::Timeout)` 为真；`Protocol/Config/Usage/Declined/Cancelled/Tool` 均为假；`CONNECT_ATTEMPTS` 落在 `2..=3` 的守卫范围内。需要真实子进程的路径不写 Rust 单测，统一由 Python 端到端覆盖。

### 7.3 环境限制（必须写进回报）

- **本任务沙箱无 Rust 工具链**：`rustc` / `cargo` 均为 `command not found`（已实测）。`cargo test`、`clippy`、`fmt`、`coverage.py` 必须在装有 rust stable（rmcp 3.17.1 要求 ≥1.88）的环境执行。
- 若开发/测试沙箱同样缺工具链：改由 CI 核对——`.github/workflows` 的 `ubuntu-latest` / `macos-latest` 矩阵（`0.3.26` 起跑通 `verify.py`，见 [docs/67](file:///workspace/r-claude-code-3t488fgd/docs/67-github-actions-matrix.md)），并在回报中明确「本机未跑 cargo test，门禁以 CI run 为依据」。
- Linux 容器已知伪失败：`timeout_stops_blocking_command`、`cancel_stops_blocking_command`（[docs/71](file:///workspace/r-claude-code-3t488fgd/docs/71-linux-sandbox-tmpdir.md) 已记录为容器进程组差异，GitHub Actions 一直为绿）。若在容器内复现，**不得计为本卡回归**，需在回报中逐条标注。
- 本卡不涉及 `windows-player`，也不需要 Windows 专属实测；`rcc` 跨平台行为一致。

---

## 8. 优先级与依赖

| 项 | 内容 |
|---|---|
| 优先级 | **P1**：用户明确指出的可靠性缺口；影响真实 stdio 服务器冷启动；改动集中在单文件、无新依赖、可回滚。 |
| 前置依赖 | 无。基线代码已具备超时、取消、子进程清理、stderr 诊断，本卡只在其上加一层有界重试。 |
| 解耦说明 | 与 MCP-02 的连接复用 / HTTP / resources / prompts / OAuth 等扩展项解耦，本卡不改变「每次操作独立子进程」架构。 |
| 后续（不阻塞本卡） | 轮次笔记（`docs/72-*.md`、`docs/OPEN-ITEMS.md` MCP-02 行更新、`docs/review/` 索引）与版本号提升，由产品/发布轮统一处理，**不在本卡范围**。 |
| 跨仓 | 不联动 `j-claude-code` 的 Java 同构实现；两仓共用回归用例但各自独立演进。 |

---

## 9. 边界（明确不改）

1. **`docs/` 全部只读**：含 `docs/OPEN-ITEMS.md`、`docs/18/28/53/63/64*.md`、`docs/review/`。它是唯一事实来源，本卡只引用不修改；轮次笔记由产品侧另开单。
2. **`README.md` / `README.en.md`**：版本号与功能描述统一在发布轮刷新（参照 `0.3.30` 的 README 轮）。
3. **`Cargo.toml` / `Cargo.lock`**：不新增依赖、不改 `version`（保持 `0.3.30`）、不动 `rmcp` 版本锁定。
4. **门禁与 CI**：`scripts/verify.py`、`scripts/coverage.py`、`scripts/accept_real.py`、`scripts/package.py`、`.github/` 一律不改；不得为了让新测试通过而放宽门禁或阈值。
5. **配置与示例**：`examples/mcp-memory.json`、配置格式、CLI usage 文本、退出码表（0/2/3/5/130）不改。
6. **`assets/`、`skills/`、`.devcontainer/`（不存在）、`third_party/`（不存在）** 不改。
7. **其它仓**：`android-player`、`frontend-kagebunshin`、`j-claude-code`、`windows-player`、`qixianchuan` 不在本卡范围，不做同构移植。
8. **不改架构**：不引入连接复用、不引入常驻进程、不引入依赖注入层或新抽象文件；重试逻辑必须留在 `src/mcp/mod.rs`。
9. **不新增可调项**：无 `retry`/`attempts` 配置字段、无 `RCC_MCP_RETRY` 之类环境变量。
10. **不改审批与权限语义**：`Kind::Mcp → Ask`、`--rules` allow/deny、拒绝计数、`Submit MCP call alone` 全部保持现状。

---

## 10. 风险与取舍（审查/测试可据此判断「是不是做多了」）

- **最坏耗时翻倍**：`timeout_ms` 上限 30000 时最坏 ≈ 60 s（+ 清理开销）。属有意取舍：只对超时重试，正常路径零成本。若审查认为不可接受，唯一允许的收紧方式是「总预算 ≤ `timeout_ms` 分摊到两次尝试」——但**不在本卡默认方案内**，改动需回到产品侧确认。
- **对永久挂起无效**：重试只覆盖瞬时抖动，不引入退避或熔断。
- **日志噪音**：仅在发生超时时输出，正常使用不可见。
- **不做连接复用的代价**：重试意味着多一次子进程启动开销，与现有架构一致（每次操作本就独立启动）。

---

## 11. 交付与回报要求

| 角色 | 交付 |
|---|---|
| 开发工程师 | 仅 `src/mcp/mod.rs` 的最小实现 + 三条日志；提交前自跑 `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`；回报中列出改动函数、日志文本、实际尝试次数与失败路径证明。 |
| 代码审查员 | 按 §4 合同与 §6 AC 逐条核对，重点：`tools/call` 是否可能重放、审批是否可能重复、两次尝试的子进程是否都回收、`MCP stderr:` 是否只 1 行、是否越界改了 §9 文件。 |
| 测试工程师 | 补齐 §7.2 全部用例并跑 §7.1 门禁；回报 Rust/Python 计数、覆盖率数字、`verify.py` 结果、以及 §7.3 的环境说明。 |

汇报模板（三行即可）：

```text
改动：src/mcp/mod.rs（<函数名>）、tests/mcp_stdio.py（+3）、tests/mcp.py（+1 断言）
门禁：cargo test 119+11 / verify.py 228 Python / coverage 92.x%
未验证：<例如 本机无 rust 工具链，clippy 以 CI run <id> 为准>
```
