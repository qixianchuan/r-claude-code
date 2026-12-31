# 55 · MCP stdio 子进程 stderr 有界采集（MCP-02 第一批）

日期：2026-12-31 · 版本：`0.3.12` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **MCP-02** 剩余项“子进程 stderr 采集”。现有 `spawn_stdio` 把子进程 `stderr` 接到 `Stdio::null()`，服务器启动/握手失败时 CLI 只返回静态 `MCP protocol or capability mismatch`（退出码 3），用户看不到服务端诊断；同时若改为直接继承 stderr 又会污染 CLI/normal 输出与交互解析。本批把 stderr 接入后台有界尾缓冲，仅在协议失败/调用失败时输出一段净化后的诊断摘要。

## 改前评审

### 范围

- `src/mcp/mod.rs`：
  - `spawn_stdio` 将 `.stderr(Stdio::piped())` 并取出 `ChildStderr`，返回四元组；新增后台 drain 任务把 stderr 持续读到 EOF，同时保留最多 2 KiB 尾部字节（避免管道写满阻塞子进程，也避免无界内存）。
  - 正常结束/超时/取消后结束子进程并等待 stderr drain 任务（最多 300 ms，超时 abort）；`list_stdio`/`perform_stdio` 在 `Error::Protocol` 时调用 `report_stderr`，`call_stdio` 在 `CallFailure::Failed` 时调用；输出 `MCP stderr: <摘要>` 到 stderr。
  - 摘要净化：UTF-8 lossy、控制字符映射为空格、压缩空白、取尾部最多 512 字符；空内容不输出。
- `tests/mcp_stdio.py`：假 MCP 服务器增加 `fail_stdio`（写超长 stderr 后退出）与 `noisy`（写 warning 后正常工作）模式；新增测试验证失败时 stderr 含尾标/被截断，成功时输出不被 stderr 污染。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.11` → `0.3.12`。
- 文档：新增设计/复核文档并同步指标。

### 决策

1. **默认不转发 stderr 到用户终端**：正常成功路径保持 stdout/stderr 干净；只有失败时打印诊断摘要，避免服务器日志混入协议/审批输出。
2. **后台 drain + 2 KiB 尾缓冲**：必须在子进程运行期间持续读取 stderr，否则超过管道缓冲会阻塞服务端；只保留尾部，因为服务端致命错误通常在最后。读取任务异常/超时不阻塞主流程。
3. **只输出净化后的 ≤512 字符摘要**：剔除控制字符/转义序列避免终端注入，限制单行输出避免刷屏；位于 `MCP stderr: ` 前缀后，不改 Exit Code/Error 枚举与主错误文案。
4. **不改 MCP 协议/工具错误语义**：`Error::Protocol` 返回码仍为 3，`CallFailure` 映射与结果文本不变；stderr 仅作额外诊断输出。
5. **不改配置/审批/取消**：仅调整 stdio 子进程 stderr 处理；超时/取消仍走既有 close/kill 流程。

### 风险

1. **敏感信息**：stderr 来自用户显式配置的本地 MCP 服务器，可能包含敏感诊断；仅失败时打印，限制 512 字符并净化控制字符，不写入会话日志/请求。
2. **阻塞风险**：drain 任务持续读取并在结束后 300 ms 内等待；子进程若被杀但 pipe 未关（孙进程继承）超时放弃并 abort 任务，不阻塞 CLI；后台任务最多泄漏到进程退出。
3. **正常路径影响**：`spawn_stdio` 返回签名变化影响 `list_stdio`/`perform_stdio`/`call_stdio` 三处；需确认 `kill_on_drop`、超时/取消后 `finish_child` 与 reader 等待顺序不改变既有测试行为。
4. **测试稳定**：stderr 写入可能异步；失败模式写 5000 字节+标记后退出，`list` 会等待 drain 完成再打印，断言标记存在与超长 `x` 被截断；`noisy` 模式验证正常输出无 `MCP stderr`。

### 验收口径

- 假服务器 `fail_stdio` 写 5000 个 `x` + `server-tail-marker` 后退出：`rcc mcp --config ... status` 退出码 3，stderr 含 `MCP stderr:`、`server-tail-marker`，不含连续超过 600 个 `x`（摘要 ≤512 字符）。
- `noisy` 服务器启动时写 `noisy warning` 后正常 discover/list：`list` 退出码 0、stdout 含 `demo.echo`，stderr 不含 `MCP stderr`/`noisy warning`。
- 既有 stdio 测试（list/schema/status、审批 call、agent 工具、规则、超时取消等）全部回归通过。
- `verify.py` Debug/Release、`coverage.py`、版本 `0.3.12`、真实模型未重跑（本机无 key）按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/mcp/mod.rs`：
  - `MAX_STDERR_BYTES=2048`、`MAX_STDERR_TEXT=512`（23-24）。
  - `spawn_stdio`（344）把 `stderr` 从 `Stdio::null()` 改为 `Stdio::piped()` 并取出 `ChildStderr`，返回四元组；`kill_on_drop(true)` 与 `cwd` 不变。
  - `capture_stderr`（369）后台循环异步读取 stderr 到 EOF，用 `VecDeque<u8>` 保持最多 2 KiB 尾部（每字节入队，满时弹出队首）；`collect_stderr`（388）最多等待 300 ms，超时 abort 任务并返回空；`finish_stdio`（432）先 `finish_child`（200 ms wait 后必要时 kill）再收集 stderr，避免子进程退出等待被 stderr 管道阻塞。
  - `stderr_text`（398）UTF-8 lossy → 控制/空白折叠为单个空格 → 取尾部最多 512 字符并去起始空白；`report_stderr`（425）非空时向 stderr 输出 `MCP stderr: <摘要>`。
  - `list_stdio`/`perform_stdio` 只在 `Err(Error::Protocol)` 时报告；`call_stdio` 只在 `Err(CallFailure::Failed(_))` 时报告；成功路径/超时/取消不输出 stderr 内容。`Error` 枚举、退出码、`CallFailure` 映射、`truncate_result`、审批/取消流程均未改。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **108 单测 + 11 离线集成 = 119**，Python 各 **213（+1，mcp_stdio 10）**，合计 **332**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8196/8849 = 92.62%**（`0.3.11` 为 8127/8778 = 92.58%；`mcp/mod.rs` 780 行/65 未覆盖=91.67%）；Release `rcc 0.3.12` **10,695,168 字节（10.20 MB）**，较 `0.3.11` 10,700,288 字节 -5,120 字节（-0.05%）。
- **回归明细**：
  - `test_stdio_stderr_is_captured_and_bounded`（`tests/mcp_stdio.py`）：假服务器 `fail_stdio` 写 `"x"*5000 + "\nserver-tail-marker\n"` 后 `SystemExit(2)`；`rcc mcp --config ... status` 退出码 3、stdout 空、stderr 含 `MCP stderr:` 与 `server-tail-marker`，且不含 `x*600`（摘要被限制在 ≤512 字符，保留尾部标记）；`noisy` 模式启动写 `noisy warning` 后正常 `list`，stdout 含 `demo.echo`，stderr 不含 `MCP stderr` 与 `noisy warning`（后台已 drain 且成功路径不转发）。
  - 既有 `test_stdio_cli_list_schema_and_approved_call`、`test_stdio_initialize_mode_and_invalid_schema`、`test_agent_mcp_dynamic_schema_and_approval`、`test_agent_mcp_rules_allow_skips_approval_and_deny_blocks`、`test_agent_mcp_declined_call_is_not_sent`、`test_agent_mcp_result_budget_and_tool_error`、`test_agent_mcp_timeout_delivers_cancel_notification`、`test_agent_mcp_flag_validation_and_default_off`、`test_agent_mcp_invalid_schema_rejected` 全部通过。
- **验收对照**：失败协议诊断有 `MCP stderr:` 前缀 + 尾标；超长 stderr 被限制到 ≤512 字符且保留尾部；正常成功路径不输出；子进程 stderr 持续 drain 不阻塞（`noisy` 模式通过）；退出码/主错误文案不变。

## 非阻塞观察

1. **敏感信息**：失败时最多向 stderr 输出 512 字符服务端诊断；本地 MCP 服务端可能输出敏感内容，用户需确认服务端可信；不写入会话日志/模型请求。
2. **尾缓冲语义**：只保留最后 2 KiB 尾部，若服务端先输出错误原因后输出大量重复日志，前部错误原因可能被挤出；摘要再取 512 字符尾部。
3. **drain 等待上限**：子进程被 taskkill/kill 后若孙进程继续持有 stderr 管道，`collect_stderr` 300 ms 超时后 abort 并放弃诊断（不阻塞 CLI，但可能丢失 stderr）；这是有界超时设计。
4. **触发范围**：仅 `Error::Protocol`（list/status/perform 握手失败等）与 `CallFailure::Failed`（工具失败/协议握手失败）时打印；`Timeout`/`Cancelled`/`Declined` 不打印 stderr。`call_stdio` 的工具返回 `isError` 文本若伴随 stderr 也会打印摘要（仅诊断，不改工具结果）。
5. **编码/控制符**：UTF-8 lossy 处理非法字节；控制/空白折叠为单空格并取尾部，避免转义序列注入终端，但 Unicode 双向控制符等未单独过滤（`char::is_control` 覆盖常见 C0/C1）。

## 结论

**通过，可提交。** `0.3.12` 为 MCP-02 补上 stdio 子进程 stderr 有界采集：后台持续 drain 保留 2 KiB 尾部，仅在协议/调用失败时输出净化后的 ≤512 字符 `MCP stderr:` 诊断；正常成功/超时/取消/拒绝路径不改变输出，退出码、错误枚举与工具语义不变。Rust 119（108 单测 + 11 离线集成）+ Python 213 = 332 测试全绿，LLVM 行覆盖 92.62%，版本 `0.3.12` 纯数字递增；尾缓冲覆盖、300 ms 收集超时与敏感信息列为非阻塞观察。

