# 38 · 会话保存失败交互降级复核（STORE-02 第一批）

日期：2026-12-30 · 版本：`0.2.13` · 基线：`1aa8b54`（`0.2.12`） · 平台：Windows x86_64 MSVC

对应需求：[34 · 会话保存失败的交互降级](../34-session-save-fallback.md)、[OPEN-ITEMS · STORE-02](../OPEN-ITEMS.md)。

## 改前评审

- **需求**：STORE-01 遗留“写失败后继续交互”。原实现在回答打印后调用 `Session::remember_with_meta`，任何 `Log::create`/`log.record` 错误都会经 `repl.rs` 的 `?` 退出整个聊天进程，用户已看到的答案来不及进入下一轮上下文。
- **方案**：给 `Session` 增加 `save_failed: bool`；存储类失败时打印一次警告、丢弃 `log`、置位 `save_failed`，当前 pair 仍推入内存 `pairs`，后续不再尝试落盘；继续沿用 100,000 对与内存上限。
- **风险 1：区分存储失败与完整性失败**：初版把所有 `log.record` 错误都降级，运行全套测试后既有 `test_external_append_is_not_overwritten` 与 `test_same_size_change` 失败（外改会话本应退出码 2）。复核后新增 `storage_failure(error)`（`src/session.rs:219`）只接受 `Session storage unavailable` 与 `Session cannot be opened`；`Session changed externally*`、`Session busy`、`Session repair failed`、链接/超限 `BAD` 等继续返回 `Err`，由 `repl.rs` 以退出码 2 结束。
- **风险 2：降级后误建新文件**：若 `log.record` 失败后仅把 `log` 置空而不置 `save_failed`，下一次 `remember` 会走 `Log::create` 新建只包含后续问答的会话文件。决策：`save_failed` 后跳过所有落盘分支，避免“两个会话”。
- **风险 3：降级后内存无界**：已保存会话原不受 `memory_bytes` 上限约束；降级后改用内存 path，`persisted == false` 时按 `MAX` 计量，达到上限仍报 `Memory session full; start a new chat`。
- **风险 4：首次创建失败路径**：`Log::create` 因 `.rcc/sessions` 不可用等返回 `IO` 时同样降级；非存储错误（如 `create` 的异常错误）保持传播。`save=false`（`--no-save`）逻辑不变。

## 改后复核

- `Session.save_failed`（`src/session.rs:79`）默认 `false`（`load` 恢复会话时为 `false`，`src/session.rs:290`）。
- `storage_failure`（`src/session.rs:219`）精确匹配 `IO` 与 `"Session cannot be opened"`；`Log::record` 的 `"Session storage unavailable"` 映射自 `IO` 常量，因此目录/文件打开/追加等存储故障进入降级；外改检测在 `record` 内仍先返回 `"Session changed externally; reopen before continuing"`，不进入降级。
- `remember_with_meta`（`src/session.rs:398-470`）：
  - `save && !save_failed` 时，已有日志走 `log.record`，首次走 `Log::create`；
  - 成功置 `persisted = true`（`Log::create` 成功打印 `Session: <id>`）；
  - 存储失败打印 `Warning: session save failed (<error>); continuing in memory without saving`，已有日志置空、`save_failed = true`；
  - 非存储错误 `return Err(error)`；
  - `persisted == false` 时按内存容量校验并累加 `memory_bytes`，随后 `pairs.push(pair)` 并返回 `Ok(())`。
- `repl.rs` 无需改动：`remember_with_meta` 成功返回后循环继续；`/history`、`/context` 和下一轮 `ask` 使用内存 `pairs`。
- **测试**：Python 新增 `test_save_failure_continues_in_memory`（阻塞 `.rcc/sessions` 后连续两问，退出码 0、警告一次、第二轮请求包含第一轮问答、阻塞文件未破坏）；`test_external_append_is_not_overwritten` 与 `test_same_size_change` 全量回归通过。全量 Rust 85 + Python 183 = **268**；`scripts/verify.py` 通过；LLVM 行覆盖 6312/6873 = **91.84%**；Release `rcc 0.2.13` 10,305,536 字节（9.83 MB）。

## 非阻塞观察

1. 部分追加可能已在磁盘留下不完整尾行；降级后不再尝试写入，后续如果用户重开该会话，`load` 的尾行修复逻辑会按既有规则截断。降级分支本身不主动修复。
2. 降级警告只打印一次；用户持续交互不会反复提示当前会话未落盘。属有意降噪；文档与 `docs/25-session-metadata.md` 已提示。
3. 没有“重试保存到原/替代路径”的 `/save` 命令；退出后仅保留此前成功落盘的前缀。后续若要支持可加显式重试命令，但需处理内存中未落盘 pair 的补写与 ID 冲突。
4. 检查点写入失败不在本批范围；`edit.rs` 的检查点 IO 错误仍原样返回。

## 结论

**通过，可提交。** STORE-02 的“存储写失败后继续交互”落地；完整性错误保持失败闭合。旧超限日志迁移、自动过期/清理与替代保存路径继续留 STORE-02。
