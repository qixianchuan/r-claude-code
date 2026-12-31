# 65 · MCP stderr 前尾保留（MCP-02 第二批）

日期：2026-12-31 · 版本：`0.3.22` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **MCP-02** 剩余项“尾缓冲可能挤出前部错误原因”。`0.3.12` 的 `capture_stderr` 只保留最后 2 KiB，`stderr_text` 又只取清理后最后 512 字符；当子进程先输出关键错误、后面持续刷日志时，前部原因会被完全挤掉。本批把 stderr 捕获改为 **前 1 KiB + 后 1 KiB**，输出时前尾各保留一半（中间以 `...` 标示省略）。

## 改前评审

### 范围

- `src/mcp/mod.rs`：
  - 新增 `StderrCapture { head, tail, truncated }`：前 `MAX_STDERR_HEAD=1024` 字节入 `head`；后续入 `tail`（`VecDeque`），超过 `MAX_STDERR_TAIL=1024` 时弹出最旧并置 `truncated=true`；整体仍限 2 KiB。
  - `capture_stderr` / `collect_stderr` / `finish_stdio` 返回 `StderrCapture`（超时 abort 返回默认空捕获）；`report_stderr` 接收 `&StderrCapture`，输出前缀仍为 `MCP stderr:`。
  - `stderr_text(capture)`：未截断时保持旧行为（清理空白/控制字符后取最后 ≤512 字符）；`truncated=true` 时清理 `head`/`tail` 后分别取前 256 与后 253 字符，以 `...` 连接（总长 ≤512）。
  - 输出条件不变：仅 `Error::Protocol`（list/status 等）与 `CallFailure::Failed`（call）输出；成功/超时/取消/拒绝仍不打印 stderr。
- `tests/mcp_stdio.py`：`fail_stdio` 脚本在超长 stderr 最前加 `server-head-marker`，既有 `test_stdio_stderr_is_captured_and_bounded` 增断言前尾 marker 均出现且不出现 600 连 `x`。
- `Cargo.toml` / `Cargo.lock`：`0.3.21` → `0.3.22`。
- 文档：新增设计/复核，同步 README、`docs/53-mcp-stderr.md`、OPEN-ITEMS、路线图、验收与源码导读。

### 决策

1. **固定 1 KiB + 1 KiB**：不扩大总内存上限（仍 2 KiB）；前部保留最早输出用于错误原因，后部保留最近输出用于收尾异常。若总输出 ≤2 KiB，不丢弃任何字节且不加 `...`。
2. **输出 256 + `...` + 253**：保持 `MAX_STDERR_TEXT=512` 上限不变；截断时优先同时保留前因后果，而不是只留最后 512 字符；中间省略用 `...` 明示，不伪造内容。
3. **不改触发条件**：`Timeout`/`Cancelled` 仍不输出 stderr（避免正常取消/超时噪声），成功/拒绝路径也不输出；本批只解决前部被挤出问题。
4. **尾部仍取最近字节**：`VecDeque` 逐字节 push/pop，与旧实现同复杂度（O(n)）；2 KiB 上限、300 ms 等待与 abort 逻辑均不变。

### 风险

1. **截断处可能切断多字节 UTF-8**：`head`/`tail` 单独按字节取后 `String::from_utf8_lossy` 会以替换符呈现截断字符；旧实现按尾部字节截断也有同样边界，可接受。
2. **输出布局变化**：超长 stderr 以前只显示末尾，现在同时显示开头并带 `...`；依赖旧精确输出文本的外部脚本需适配，前缀 `MCP stderr:` 不变。
3. **`truncated` 判定**：超过 2048 字节才置位；恰好 2048 字节不截断、不加省略号。
4. **`...` 标记与真实内容重名**：若真实 stderr 也含 `...` 无法区分；仅作可读性提示，不用于机器解析。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；既有 MCP stderr 测试扩展断言通过（Python 总数不变，仍 219；Rust 119 + Python 219 = 338）。
- `coverage.py`、Release 体积与版本 `0.3.22` 实际回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `c932bb3b`（`0.3.21`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| 捕获上限 | `StderrCapture` 前 `MAX_STDERR_HEAD=1024` 字节入 `head`，其余进 `tail`（容量 `MAX_STDERR_TAIL=1024`）；队列满弹最旧并置 `truncated=true`，总量仍 2048 字节；`bytes()` 为 head+tail 拼接，≤2048 时与旧全量一致 |
| 输出逻辑 | 未截断：清理空白/控制字符后取最后 ≤512 字符，与旧 `stderr_text` 等价；截断：head 清理后取前 256、tail 清理后取后 253，` ... ` 连接（≤512）；任一侧空时只输出另一侧 |
| 触发条件 | 仍仅 `Error::Protocol` 与 `CallFailure::Failed(_)` 调 `report_stderr`；成功/超时/取消/拒绝不打印；`MCP stderr:` 前缀不变 |
| 异步等待 | `finish_stdio`/`collect_stderr` 仍 300 ms 等待后 abort 返回默认空捕获；`capture_stderr` 逐字节 push 保持 O(n) |
| 测试覆盖 | `fail_stdio` 脚本前置 `server-head-marker` + 5000 `x` + `server-tail-marker`；断言前尾 marker 与 `...` 出现、600 连 `x` 不出现；`noisy` 正常路径不输出；既有 MCP stdio 10 项全部通过 |
| 格式与编译 | `cargo fmt` 已执行；`verify.py` 含 `cargo fmt --check`、clippy `-D warnings`、Debug/Release 全量通过；无新依赖 |
| 覆盖率 | LLVM 行覆盖 **8406/9083 = 92.55%**（`0.3.21` 8372/9047 = 92.54%；+34 行覆盖、+2 行未覆盖；门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.22`；`rcc.exe` **10,648,064 字节（10.15 MB）**（`0.3.21` 10,706,944，-58,880 / -0.55%） |
| 文档同步 | 新增 `docs/63-mcp-stderr-head-tail.md`；同步 `docs/53-mcp-stderr.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：字节截断可能切开多字节 UTF-8（lossy 呈现）；超长 stderr 输出布局由“仅尾部”变为“头 ... 尾”，前缀不变；`Timeout`/`Cancelled` 仍不输出 stderr；`...` 仅作可读分隔。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 219 tests ... OK`（Debug 与 Release 两轮）。
- `coverage.py`：`Coverage gate passed: 8406/9083 lines; required 85.0%`；`TOTAL ... 9083 677 92.55%`。
- `rcc.exe --version`：`rcc 0.3.22`；`Length 10648064`。
