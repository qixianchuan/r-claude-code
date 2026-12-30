# 34 · 会话保存失败的交互降级（STORE-02 第一批）

日期：2026-12-30 · 版本：`0.2.13` · 平台：Windows x86_64 MSVC（实测）

对应 [25 · Pair 可选元数据与清理策略](25-session-metadata.md) 与 STORE-01/02 剩余项“写失败后继续交互”：会话落盘遇到**存储不可用**时，不再让整个 `chat` 进程异常退出，而是给出警告并把当前会话降级为内存模式继续交互；**外改、锁冲突等完整性错误仍保持失败闭合**。

## 行为

- 触发降级仅限存储类错误：
  - `Session storage unavailable`（`IO`：会话目录/文件打不开、创建或追加失败等）；
  - `Session cannot be opened`（打开会话文件的操作系统错误）。
- 不影响完整性错误的原行为（继续返回错误、`chat` 退出码 2）：
  - `Session changed externally; reopen before continuing`
  - `Session changed externally`
  - `Session busy`
  - `Session repair failed`
  - 链接/重解析点、超限等 `BAD` 校验
- 降级过程（`Session::remember_with_meta`，`src/session.rs:398-470`）：
  1. 首次 `Log::create` 失败或已有 `log.record` 失败且属于存储类错误；
  2. 向 stderr 打印一次 `Warning: session save failed (<原因>); continuing in memory without saving`；
  3. 丢弃 `self.log`、设置 `save_failed = true`，**后续不再尝试创建新日志文件**，避免出现只含后续问答的新会话；
  4. 当前问答仍加入 `self.pairs`，继续参与后续 `/history`、`/context` 与模型上下文；
  5. 降级后的会话按内存上限（`MAX`）计量，达到上限仍返回 `Memory session full; start a new chat`；
  6. 用户可用 `/clear` 开新会话，或退出后重开（磁盘上已成功写入的前缀保留）。
- 首次保存失败（`Log::create`）与已有会话续写失败（`log.record`）走同一降级语义；其它 `Err` 仍原样向上传播。

## 测试与验收

- Python `tests/session.py` 新增 `test_save_failure_continues_in_memory`：将 `.rcc/sessions` 占位为普通文件，运行默认落盘的 `chat` 连续提问两轮；断言退出码 0、两轮答案均输出、stderr 恰好一次 `session save failed` 警告、第二轮模型请求仍包含第一轮问答（内存上下文保留）、阻塞文件未被破坏。
- 既有完整性用例继续通过：`test_external_append_is_not_overwritten` 与 `test_same_size_change` 仍以退出码 2 拒绝对外改会话续写（改前评审中第一次实现把外改也降级了，全套测试发现后收紧为仅存储错误降级，见 [38 复核](review/38-session-save-fallback.md)）。
- 全量：Rust **85**（74 单测 + 11 离线集成）+ Python **183** = **268** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 183 项 Python）。
- LLVM 行覆盖 **6312/6873 = 91.84%**（门限 85%）。
- Release `rcc 0.2.13`，10,305,536 字节（9.83 MB）。

## 已知边界（STORE-02 剩余）

- 降级后会话只存在内存中，退出即丢失；没有“保存到替代路径/重试保存”命令。（重试保存已由 `0.2.18` 落地，见 [39 · 会话保存重试](39-session-save-retry.md)；保存到替代路径/导出仍未实现）
- 追加过程中若发生部分写入，磁盘文件可能保留部分尾行；当前实现不自动清理或重试，需按 [25](25-session-metadata.md) 的损坏尾行修复规则在后续恢复时处理（降级分支不保证已损坏日志可恢复）。
- 旧版本超过 16 MiB/100,000 对的日志迁移、自动过期/清理、压缩归档仍未实现。
- 不处理检查点（`checkpoints`）写入失败；检查点 IO 错误仍原样返回。
