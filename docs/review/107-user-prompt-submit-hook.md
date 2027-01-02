# 107 · UserPromptSubmit hook 复核（HOOK-02：模型请求前的提示词闸门）

日期：2027-01-02 · 版本：`0.3.61` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应 [102 · UserPromptSubmit hook](../102-user-prompt-submit-hook.md) 与 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **HOOK-02**：在既有 `PreToolUse` / `PostToolUse` / `Stop` 之外补第四个事件 `UserPromptSubmit`，在模型请求前按同一严格 JSON 决策协议放行或拒绝本次输入；未信任 hooks 或未配置该事件时零变化。

## 改前评审

### 范围

- `src/hooks.rs`：新增 `UserPromptSubmit` 配置字段与校验（`validate_entries(..., false)`）、`Hooks::user_prompt_submit`、`prompt_payloads`（`{"event":"UserPromptSubmit","prompt":"..."}`）；共享 `ChainBudget` 与 `run_entry`。
- `src/main.rs`：`ask` 在 `try_run` 前调用提示词 hook；阻断时恢复 `denials`、返回 `Status::Blocked` + `Message::Meta`；`main` 打印原因并退出码 2；`USAGE` 同步事件列表。
- `src/repl.rs`：`Status::Blocked` 分支打印原因并继续，不保存本轮。
- `src/lib.rs`：`Status::Blocked`（退出码 2）。
- `tests/hooks.py`：3 个 e2e。

### 决策

1. **同一严格 JSON 协议**：空 stdout 或 `{"decision":"allow"}` 放行；`block`、非零退出、超时、截断、非法 JSON 均 fail-closed。不引入 Java 版的 exit 2/stderr 或 stdout 追加文本协议，避免同一仓库内两套 hooks 决策语义。
2. **只拦截不改写**：`updated_input` 被忽略，stdout 不拼入提示词；需要提示词改写或附加上下文另立字段与预览，避免脚本输出吞掉或污染用户原话。
3. **闸门位置**：`ask` 内、`Registry` 就绪后与事件 sink/`try_run` 前；`-p` 和 `chat` 共用，拒绝时服务器请求数为 0。`--share-project` 的本地只读扫描仍先完成。
4. **显式状态**：`Status::Blocked` 与 `Cancelled`/`ProtocolError` 区分；`-p` 退出码 2；chat 打印 `Hook blocked: reason; turn not saved` 后继续。
5. **无新开关、无 matcher**：沿用 `--trust-hooks DIR`；`matcher` 只允许省略/`*`，四类事件合计 32 上限，共享 `total_timeout_ms` 预算。
6. **范围最小**：不改 Pre/Post/Stop 既有逻辑、改写链、审计或权限判定；子代理不运行项目 hooks。

### 风险

1. **事件载荷字段名**：采用 `prompt`（与 Java 版一致），事件 JSON 保持 rcc 既有扁平结构（不嵌套 `input`）；文档与 e2e 钉死。
2. **阻断后的 UI 呈现**：新增 `Status::Blocked` 需同步 `exit_code`/`Display`、main 与 repl；若漏改会落到通用状态文案或错误退出码。
3. **共享预算**：提示词 hook 计入同一问题的 `total_timeout_ms`，可能让后续 Pre/Stop 更快耗尽；这是“同一问题全部 hook 事件共享”的预期结果，需在文档写明。
4. **同步与取消**：提示词 hook 同步执行，Ctrl+C 要等当前 hook 批次/超时/预算；与 Pre/Post 一致，列为边界。
5. **覆盖率**：新增分支若未覆盖会拉低覆盖率；新增 1 单测 + 3 e2e 覆盖拒绝、非法输出、放行与 chat 分支。

## 改后复核

日期：2027-01-02 · 基线 `749afe8`（`0.3.60`）。

| 项 | 结果 |
|---|---|
| 默认行为 | 未传 `--trust-hooks` 时 `Hooks::empty()` 直接 `Ok(())`，模型请求照常发出；既有 163+11 单测与 262 Python 用例全部通过 |
| 配置校验 | `UserPromptSubmit` 只接受省略/`*` matcher，`matcher:"Read"` 加载报 `Invalid hook matcher`；计入 16/32 上限与 `total_timeout_ms` 预算 |
| 载荷 | stdin/env 均为 `{"event":"UserPromptSubmit","prompt":"hello prompt"}`，不含 `tool` 字段；env 沿用 1024 字符、stdin 3800 字符/16 KiB 截断规则 |
| 失败闭合 | block 决策、非 JSON 输出、非零退出均返回阻断原因；`-p` 退出码 2、stderr 含 `Hook blocked: ...`，模型请求数 0 |
| 放行 | `{"decision":"allow"}` 后照常请求模型并输出答案；不含 `--trust-hooks` 时同配置不加载、请求数 1 |
| chat 拒绝 | 阻断后 stderr 为 `Hook blocked: no-chat-prompt; turn not saved`，进程继续执行后续 `/exit`，不保存本轮、无模型请求 |
| 取消 | 提示词 hook 返回 `hook cancelled` 时 `ask` 返回 `Status::Cancelled` 且恢复 `denials` |
| 本地验证 | `verify.py` `VERIFY_EXIT=0`：Rust **164 单测 + 11 离线集成 = 175**；Python **265**（12 文件，`hooks.py` 18 项）；合计 **440**；Debug/Release 均 `Ran 265 tests ... OK` |
| 覆盖率 | `coverage.py` `COVERAGE_EXIT=0`：**11824/12633 = 93.60%**（门槛 85%）；`hooks.rs` 95.78%（行） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` = `0.3.61`；`target/release/rcc.exe` **10,829,312 字节（10.33 MiB）** |
| 第三方与文档 | `third_party.py --check`（默认 Cargo 环境）通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined；新增设计 102、复核 107，同步 README/README.en、OPEN-ITEMS、验收、文档索引与 review 索引 |
| 边界 | 只支持放行/拒绝（不改写/不附加上下文）；同步执行；在本地扫描后、模型请求前运行；子代理不触发；未实测 Linux/macOS 与真实模型 |

### 结论

本地 Windows 全量门禁通过，未发现阻塞问题。`UserPromptSubmit` 作为第四个 hooks 事件按 fail-closed 语义落地，默认路径不变；SH-01/HOOK-02 其余未结边界仍在 `OPEN-ITEMS`。

### 实测输出

- `cargo test --locked --offline hooks::tests`：`17 passed`；`python tests/hooks.py -v`：`Ran 18 tests ... OK`。
- `python scripts/verify.py`：`VERIFY_EXIT=0`；Python 清单 `total: 265`，Debug/Release 各 `Ran 265 tests ... OK`。
- `python scripts/coverage.py`：`Coverage gate passed: 11824/12633 lines; required 85.0%`；TOTAL 行覆盖 `93.60%`。
- `cargo build --locked --offline --release`：`rcc 0.3.61`，`10829312` 字节。
