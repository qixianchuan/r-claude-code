# 90 · MCP 握手与列表阶段的 ESC 取消（MCP-02）

日期：2027-01-02 · 版本：`0.3.49` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · MCP-02](OPEN-ITEMS.md)（“握手/列表阶段仅 Ctrl+C + timeout（ESC 仅调用阶段）”）。本批把增强终端中的 ESC 取消从 `tools/call` 扩展到 MCP 的握手（`serve_with_lifecycle`）与 `tools/list` 请求，使交互调用路径在等待初始化或工具列表时也能立即取消；CLI、非 TTY 与启动期工具发现保持原样。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `request` 只 `select!` `tokio::signal::ctrl_c()` 与 `timeout`，没有 `editor::cancel()` 分支；`call_stdio` 的初始化握手与 `list_tools` 都经 `request` 等待 | 增强终端中用户在握手或列表阶段按 ESC 没有任何反应，只能等到 `timeout_ms` 超时或按 Ctrl+C |
| 2 | ESC 只接在 `call_stdio` 的 `call_tool` 那一处 `select!` 上（`editor::cancel(), if interactive`），同一调用之前的两步却不响应 ESC | 同一次 MCP 调用在三步中的取消行为不一致：调用阶段可 ESC，前置握手/列表阶段不可 ESC |
| 3 | 启动期 `Bridge::load` 的 `list_stdio`、`rcc mcp` 的 `perform_stdio`/`list_stdio` 没有进入 raw 模式，也不应读取键盘 | 取消能力必须在交互与非交互路径间显式区分，不能无条件监听 ESC |
| 4 | 没有锁定请求取消优先级的回归测试 | 后续重构 `request` 的 `select!` 时可能丢掉取消分支或让超时先于取消生效 |

## 二、行为

1. `request` 增加 `interactive: bool` 参数：构造取消 future，`interactive` 为真时等待 `crate::editor::cancel()`，为假时等待 `std::future::pending::<()>()`；随后调用新的 `request_cancelable(ms, future, failure, cancel)`。
2. `request_cancelable` 用 `tokio::select! { biased; ... }`，顺序固定为：取消 future 就绪 → `Err(Error::Cancelled)`；`ctrl_c()` → `Err(Error::Cancelled)`；`timeout(Duration::from_millis(ms), future)` 完成 → 超时映射 `Error::Timeout`、内部错误映射 `failure`、成功值原样返回。
3. `list_tools` 增加 `interactive: bool` 并把它传给分页 `tools/list` 的 `request`（`list_all_tools_with_max_pages(8)`），因此握手之后、工具 schema 校验之前的列表等待也可被 ESC 取消。
4. `call_stdio` 增加 `interactive: bool` 参数，仅该路径把 `interactive` 传给初始化 `serve_with_lifecycle` 与 `list_tools`；随后 `call_tool` 的 `select!`（ESC 仅 `interactive`、Ctrl+C、timeout，取消/超时后 50 ms 再关闭并清理子进程）保持不变。所有 `client.close()` 请求固定传 `false`。
5. `interactive` 只在 `Bridge::call` 已成功 `editor::Raw::enter()`（`live == true`）时为真：增强终端 REPL 的 MCP 工具调用路径。以下路径一律传 `false`：`run_action` 的列表与调用（`rcc mcp` CLI）、`perform_stdio`、`list_stdio`、`Bridge::load` 的启动期发现，以及所有 close。非交互路径仍可用 Ctrl+C 与超时取消。
6. 握手/列表被取消时 `request_cancelable` 返回 `Error::Cancelled`，经 `map_error` 变成 `CallFailure::Cancelled`；`Bridge::call` 在 `CallFailure::Cancelled` 时把停止标志置真，Agent 主循环将其映射为 `Outcome::Cancelled` 并退出 130（既有行为）。`call_stdio` 的结束流程不变：future 被丢弃后 `finish_stdio` 等子进程 200 ms，仍存活则 `kill_child` 结束进程树；`Cancelled` 与失败/超时一样在 stderr 捕获非空时输出净化诊断。
7. 只有已发出的 `call_tool` 取消才发送 `notifications/cancelled`；握手/列表阶段的取消不发送该通知，直接丢弃 future 并按进程级清理收尾。
8. `--mcp-config` 帮助文本追加：`In the enhanced terminal, ESC cancels an in-flight MCP handshake, tool list, or call.`。版本升至 `0.3.49`；不新增配置项、环境变量、命令或输出格式。
9. 新增 Rust 单测 `request_cancellation_preempts_handshake_and_list_waits`，直接驱动 `request_cancelable` 覆盖取消先于挂起 future 与成功先于未就绪取消两种情况。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` | 全部通过；Rust 145 个单测 + 11 个离线集成（0.3.48 为 144 + 11） |
| 单测 `request_cancellation_preempts_handshake_and_list_waits` | `request_cancelable(30_000, pending::<Result<(), ()>>(), Error::Protocol, ready(()))` 返回 `Err(Error::Cancelled)`；`request_cancelable(30_000, ready(Ok::<u8, ()>(7)), Error::Protocol, pending::<()>())` 返回 `Ok(7)` |
| 专项 MCP Python 套件 | `python -m unittest discover -s tests -p "mcp*.py" -q` → `Ran 21 tests ... OK`（`mcp` 9 + `mcp_stdio` 12） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 243 项（无新增 Python 用例），Debug 与 Release 两轮均 `Ran 243 tests ... OK`（42.479s / 39.438s） |
| `python scripts/coverage.py` | 门禁通过：`COVERAGE_EXIT=0`，`10337/11101 lines; required 85.0%`（93.12%；0.3.48 为 10297/11059 = 93.11%）；本轮 Python 50.134s |
| Release | `rcc --version` 输出 `rcc 0.3.49`；`target/release/rcc.exe` 10,822,144 字节（10.32 MiB；0.3.48 为 10,856,448 字节） |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.49`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |

## 四、为什么不是别的做法

- **把 ESC 做成 `request` 的显式 `interactive` 开关，而不是无条件监听**：`rcc mcp` CLI、启动期 `Bridge::load` 与非 TTY 路径没有进入 raw 模式，不应消费终端按键；关闭时使用 `pending()` 让 ESC 分支永不就绪，避免改变这些路径的输入行为。
- **抽出 `request_cancelable` 接收任意取消 future，而不是每个调用点复制 `select!`**：取消分支、Ctrl+C 与超时的优先级只维护一处；同时可用 `ready(())`/`pending()` 在普通单测中确定性地验证“取消先于挂起请求”和“先完成则返回成功”，不依赖真实终端或计时。
- **`biased` 且取消排在超时之前**：多个分支同时就绪时（例如请求已完成或刚好超时），取消应稳定获胜，行为可预测且与工具调用阶段已有的 `biased` 顺序一致。
- **把开关只接到 `Bridge::call` 的 `call_stdio`**：这是唯一在 `Raw::enter()` 之后运行、且三步（握手、列表、调用）都属于同一次交互请求的路径；其他调用点保持 `false`，范围最小，`-p`、脚本与启动发现都不受影响。
- **close 固定 `false`**：取消或超时后清理 close 请求不应再被第二次 ESC 打断，否则可能吞掉按键并延迟子进程清理；清理使用原有 timeout 语义。
- **握手/列表取消不发送 `notifications/cancelled`**：该通知经 rmcp 的 cancel-on-drop 机制仅用于已发起的请求（当前为 `call_tool`）；初始化可能尚未完成，直接丢弃 future 后以“等 200 ms → 杀进程树”清理更简单可靠，也与现有 close/进程生命周期一致。
- **不改错误映射与超时**：取消复用 `Error::Cancelled → CallFailure::Cancelled → stop → Outcome::Cancelled` 的既有链路；超时仍是 `Error::Timeout`/`CallFailure::Timeout`，不新增状态或文案。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/mcp/mod.rs:219` | `async fn request<T, E>(ms, future, failure, interactive)`：按 `interactive` 选择 `crate::editor::cancel()` 或 `std::future::pending::<()>()`，调用 `request_cancelable` |
| `src/mcp/mod.rs:235` | `async fn request_cancelable<T, E>(ms, future, failure, cancel)`：`biased;` 的取消、Ctrl+C、超时分支 |
| `src/mcp/mod.rs:249` | `async fn list_tools(..., interactive: bool)`：把 `interactive` 传入分页 `tools/list` 的 `request` |
| `src/mcp/mod.rs:756` | `Bridge::call`：仅在 `live` 且 `Raw::enter()` 成功后传 `interactive = true` 给 `call_stdio` |
| `src/mcp/mod.rs:826` | `async fn call_stdio(..., interactive: bool)`：初始化握手（:844）与 `list_tools`（:854）传 `interactive`；`call_tool` 的 `select!`（:863）不变；两处 `client.close()`（:858、:877）固定 `false` |
| `src/mcp/mod.rs:291` | `run_action` 的 `list_tools(..., false)`；`perform_stdio`（:608）、`list_stdio`（:791）、`Bridge::load` 的 `list_stdio`（:675）均为非交互 |
| `src/mcp/mod.rs:1023` | 单测 `request_cancellation_preempts_handshake_and_list_waits` |
| `src/main.rs:458` | `USAGE` 的 `--mcp-config` 行追加增强终端 ESC 取消说明 |
| `src/main.rs:295` | 既有的 `CallFailure::Cancelled => Outcome::Cancelled` 映射（未改，现覆盖握手/列表取消） |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.48` → `0.3.49`；`THIRD-PARTY.md` 头行同步 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；单测 145、离线集成 11。
- `request_cancelable` 在取消 future 先就绪时立即返回 `Err(Error::Cancelled)`，在请求成功且取消未就绪时返回 `Ok`；取消分支优先于超时与 Ctrl+C。
- `list_tools` 与 `call_stdio` 的初始化、列表等待在 `interactive == true` 时响应 ESC；所有 CLI、启动发现、非 TTY 路径传 `false`；`call_tool` 与 close 的既有行为不变。
- 增强终端中取消 MCP 调用（含握手/列表阶段）返回 `CallFailure::Cancelled`，Agent 停止标志置真并以 130 退出；子进程清理与 stderr 诊断行为保持既有语义。
- `python scripts/verify.py` 退出 0：12 个文件 243 项，Debug 与 Release 两轮通过；`python scripts/coverage.py` 通过 85% 门禁，本批 10337/11101 = 93.12%。
- Release `rcc --version` 为 `rcc 0.3.49`；`THIRD-PARTY.md` 头行已同步且 `--check` 通过。

## 七、已知边界

- ESC 只在增强终端且已进入 `Bridge::call` 的 live raw 模式时生效；Agent 启动期 `Bridge::load` 的工具发现发生在 REPL 进入 raw 之前，仍只支持 Ctrl+C 与 timeout；`rcc mcp` CLI、`-p` 与非 TTY 路径也不响应 ESC。
- 没有新增真实终端/伪终端 ESC 注入 e2e：本机未安装可选的 `pywinpty`（`import winpty` 为假），`scripts/pty_smoke.py` 不可用；本批回归是 `request_cancelable` 的 Rust 单测（加既有 MCP 子进程套件），`Bridge::call` 从 live 到 `interactive` 的连线和真实终端按键路径未在本批自动化覆盖，仍按 MCP-02/REL-01 边界进入后续实机复核。
- 握手/列表阶段取消不发送 `notifications/cancelled`，仅丢弃 future 后等待 200 ms 再终止子进程树；服务器端可能只观察到连接关闭或进程被杀，不做远端回滚。
- 取消会置停止标志并结束当前 Agent 轮次（130），不保证服务器端已经发生的副作用被撤销。
- 未改变 MCP-02 的其他边界：HTTP/SSE 传输、跨请求持久连接、resources/prompts/sampling/tasks、OAuth/HTTP 头、结果截断前整包解析内存、子代理内不开放 MCP 等。
- 仅在 Windows 11 x86_64 MSVC 本地实测；其他平台执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
