# 43 · 会话保存重试复核（STORE-02 第二批）

日期：2026-12-30 · 版本：`0.2.18` · 基线：`e467496`（`0.2.17`） · 平台：Windows x86_64 MSVC

对应需求：[39 · 会话保存重试](../39-session-save-retry.md)、[OPEN-ITEMS · STORE-02](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：`chat` 新增 `/save`，对 `0.2.13` 降级后的内存会话做一次人发起的重试落盘；成功恢复常规落盘，失败保持降级。版本 `0.2.18`。
- **背景**：`0.2.13` 让存储类失败降级为内存会话继续交互，但 [34](../34-session-save-fallback.md) 的已知边界明确写着“降级后会话只存在内存中，退出即丢失；没有保存到替代路径/重试保存命令”。存储恢复（磁盘释放、目录重建、权限修复）后用户没有任何手段把已有问答写回磁盘。
- **风险 1：续写失败时 `Log` 已被丢弃，无法对原日志续写**：`remember_with_meta` 在 `log.record` 失败后执行 `self.log = None`，id、锁与 `observed`/`committed` 字节全部丢失。决策：降级时**保留 `Log`、只置 `save_failed`**。复核 [38](38-session-save-fallback.md) 风险 2 的前提——“只置空不置 `save_failed` 会让下一次 `remember` 走 `Log::create` 新建只含后续问答的文件”——本方案置了 `save_failed`，落盘分支被 `save && !save_failed` 整体跳过，不会新建文件；锁随 `Log` 保留到进程退出，降级期间其它进程 `--resume` 仍得 `Session busy`，与常规会话一致。
- **风险 2：重试误写重复问答**：首次创建失败（场景 A）时磁盘无文件，重试须写入全部内存问答；续写失败（场景 B）时磁盘已有前缀，重试若再写全部会出现重复。决策：`Session` 新增 `persisted: usize`，不变量为 `pairs[..persisted]` 已完整落盘；常规落盘成功推进、`load` 置为 `pairs.len()`、降级不变。A 路径写 `pairs[..]`，B 路径只写 `pairs[persisted..]`。
- **风险 3：批量追加中途失败导致状态与磁盘不一致**：决策：逐条 `Log::record`，成功一条推进一次；失败即停，已写入部分保留在磁盘并推进 `persisted`，内存计量按剩余未落盘问答重算；不回滚、不抛进程级错误。
- **风险 4：重试比不重试更糟（外改被覆盖、进程退出）**：决策：重试沿用 `Log::record` 的外改检测（长度 + mtime），外改时返回 `Session changed externally*` 并保持降级；`/save` 是交互命令，错误只打印、不计入退出码，与 `/resume` 一致。
- **风险 5：`--no-save` 被隐性翻转**：`save == false` 时 `save_failed` 恒为 `false`，若只按 `degraded()` 判断会误报“已在保存”。决策：REPL 层先判 `save`，再判 `degraded()`；`--no-save` 会话的 `/save` 只打印 `Saving is disabled by --no-save`。
- **风险 6：`Log::create` 改为切片后写出只有 meta 的无效日志**：`load` 对空 pairs 返回 `BAD`，若 `create` 接受空切片会生成永远无法恢复的文件。决策：`create` 对空切片直接返回 `BAD`。
- **测试设计**：场景 A 用 `.rcc/sessions` 占位文件阻塞 `Log::create`（沿用 `test_save_failure_continues_in_memory` 手法）；场景 B 需要在 rcc 进程**持有**日志时让 `record` 失败——Windows 上不能删除/改名被占用目录，改用只读属性：`OpenOptions::write(true).open()` 对只读文件失败返回 `Session cannot be opened`（`storage_failure` 接受），且只读属性不影响 mtime，解除后重试不会误触外改检测（已实测 `os.chmod` 不改 mtime）。

## 改后复核

- `src/session.rs`：
  - `Pair::memory_cost`（64）抽出原 `remember_with_meta` 内联的内存计量，供降级计量与重试后重算复用。
  - `Session.persisted: usize`（91）：`Default` 为 0，`load` 置为 `pairs.len()`（308），`remember_with_meta` 在 `pairs.push` 之后 `if on_disk { self.persisted += 1 }`（483），保证不变量 `persisted <= pairs.len()` 在每一步成立。
  - `Log::create(identity, &[Pair])`（189）：空切片返回 `BAD`；`for pair in pairs` 逐条 `append`，`MAX` 检查沿用 `append` 内部；常规路径传 `slice::from_ref`。
  - `remember_with_meta`（422）：局部变量 `persisted` 改名 `on_disk` 避免与字段混淆；续写失败分支**删除** `self.log = None`（448 注释说明保留原因）；首次创建失败分支不变（`self.log` 本就是 `None`）。
  - `degraded()`（490）/ `pending()`（494）/ `memory_cost()`（497）三个访问器。
  - `retry_save`（506）：非降级直接 `Ok((false, 0))`；`self.log.take()` 取出 `Log`，`log.is_none()` 时先把 `persisted` 归零；`Some` 分支对 `self.pairs[persisted..]` 逐条 `record`，成功一条推进一次 `written`，失败即 `break`；`None` 分支走 `Log::create` 写全部、`written = pairs.len()` 并标 `created`；无论成功失败都把 `log` 放回、`persisted += written`、`memory_bytes` 按剩余未落盘重算；失败打印 `Warning: session save failed again (<原因>); <已写> of <待写> pairs saved, still in memory` 并返回原因；成功清除 `save_failed` 并打印 `Saved N pairs to [new ]session <id>`。
- `src/repl.rs`：`HELP`（12）加 `/save` 与一行说明；`/save` 分支（336–343）依次判 `!save` → `!degraded()` → `if let Some(client) = &engine`，重试结果由 `retry_save` 自行打印，REPL 层 `let _ =` 忽略 `Result`，**不写 `last_exit`**，与其它交互命令一致。
- **借用设计**：`retry_save` 用 `self.log.take()` 把 `Log` 移到局部变量，避免 `&mut self.log` 与 `&self.pairs` 的同时借用；`Log::create(identity, &self.pairs)` 只借 `pairs`，返回值不含生命周期，随后 `self.log = Some(new)` 可通过 NLL。
- **验证**：`cargo fmt`、`cargo clippy --locked --all-targets -- -D warnings` 通过；`python scripts/verify.py` Debug/Release 各 191 项 Python 通过；`python scripts/coverage.py` 门限通过（6848/7418 = 92.32%，未设 `RCC_COVERAGE_PTY`）；`session.rs` 95.86%、`repl.rs` 86.27%；`/save` 分支三个可达条件各命中（`--no-save` 提示 ×1、`already being saved` ×1、实际重试 ×2），仅 `if let` 的隐式 `None` 分支计数为 0（逻辑不可达）。Release `rcc 0.2.18` 10,281,472 字节（9.81 MB）。
- **测试**：Rust 单测 82（新增 `save_retry_contract`，隔离子进程内覆盖 A 新建 / B 追加且 `log.is_some()` / C 外改失败闭合 / D 非降级 no-op / 空切片）+ 离线集成 11 = 93；Python 191（新增 `test_save_retry_creates_log_after_storage_recovers`、`test_save_retry_appends_after_storage_recovers`、`test_save_without_failure_is_a_no_op`）。0.2.13 原有的 `test_save_failure_continues_in_memory` 与 `test_failure_not_saved` 继续通过，降级行为未被破坏。
- **测试实现要点**：Python 侧 `recover_after_warning` 用 `stderr.readline()` 读到 `session save failed` 后才解除阻塞，确保阻塞解除发生在 `remember_with_meta` **失败之后**（答案先打印再保存，仅凭 stdout 同步会让第一问意外保存成功）；`readline` 消费的前缀需与 `communicate()` 的剩余 stderr 拼接后再断言计数。场景 B 用 `os.chmod(path, 0o444)`：Windows 上只读属性让 `OpenOptions::write(true).open()` 失败为 `Session cannot be opened`（`storage_failure` 接受），只读打开仍成功（`load` 路径不受影响），且不改 mtime，解除后重试不误触外改检测。

## 非阻塞观察

1. `retry_save` 的 `None` 分支用 `Log::create` 写 `pairs[..]`。改前评审时这里 `written = pending`，隐含 `persisted == 0`；改后复核收紧为代码保证：`log.is_none()` 时先把 `persisted` 归零（“没有 `Log` 就意味着磁盘上什么都没有”），再 `written = pairs.len()`。即使将来有别的路径把 `log` 置空，不变量 `persisted <= pairs.len()` 与“磁盘内容 = `pairs[..persisted]`”仍然成立。
2. 降级期间保留 `Log` 意味着 `.lock` 句柄一直被持有；用户若在另一个终端 `--resume` 同一会话仍得 `Session busy`。这与常规会话一致，但比 `0.2.13`（置空后释放锁）更严格——是有意为之，避免两个进程同时写同一日志。
3. 场景 B 中若降级原因是 `append` 回滚失败（`set_len` 也失败）留下的尾行，重试会以 `Session changed externally` 失败且后续重试持续失败。这与 [34](../34-session-save-fallback.md) 的"部分写入尾行"边界一致，本批不扩大处理范围。
4. `/save` 成功后的 `Saved N pairs to new session <id>` 一行承担了 `0.2.13` 之前 `Session: <id>` 的"告知新会话 id"职责；没有额外打印 `Session:` 行，避免同一 id 出现两次。
5. 二进制大小 10,281,472 字节，比 HEAD 记录的 10,348,032 少 6,144 字节（0.06%）。同一 rustc 1.101.0 / 同一 `Cargo.lock`，差异来自链接器或构建环境（本机从零构建的基线二进制为 10,341,888），与功能无关。

## 结论

**通过，可提交。** `/save` 让 `0.2.13` 的降级会话在存储恢复后有一条人发起的写回路径：首次创建失败新建、续写失败追加，`persisted` 游标防止重复写入，外改时失败闭合且不退出进程。保留 `Log` 的改动经 0.2.13 原有降级测试与新增 B/C 场景共同验证。"仅原路径 / 不支持导出"继续挂 STORE-02。
