# 51 · 会话导出 `/export`（STORE-02 第一批）

日期：2026-12-31 · 版本：`0.3.10` · 平台：Windows x86_64 MSVC（实测）

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **STORE-02** 剩余项“保存到替代路径/导出”。此前会话只自动写入 `%LOCALAPPDATA%/.rcc/sessions/*.jsonl`（其他系统 `$HOME/.rcc/sessions`），无法把当前问答导出为可读文本；降级为内存会话时也只能 `/save` 回原日志或 `/clear`。本批新增显式 REPL 命令 `/export PATH`。

## 行为

- 输入 `/export PATH`：命令后全部原始文本 `trim` 后作为路径，支持含空格路径；空路径打印 `Usage: /export PATH`，不写文件。
- 成功：在 PATH 新建文件并写入 Markdown，stdout 打印 `Exported N pairs to <PATH>`（经 `print_safe` 过滤控制字符）。
- 导出内容来自当前内存 `Session.pairs`（已成功的完整问答），格式固定：
  ```markdown
  # rcc session export

  Session: <id>
  Pairs: <n>

  ## Question 1

  <question>

  ### Answer 1

  <answer>
  ```
  `Session:` 为当前会话 id，未落盘/`--no-save` 时为 `(new)`；不含时间戳、用量或工具元数据。
- **只写新文件**：`create_new(true)` 创建目标，目标已存在（普通文件、符号链接、目录冲突）返回 `Export destination already exists`；不自动创建父目录，父目录缺失等其它打开错误返回 `Export failed`；`write_all`/`sync_all` 失败时删除新建文件并返回 `Export failed`。
- 不修改原会话 JSONL、不推进 `persisted`、不解除 `save_failed`、不写 `sessions` 目录；`--no-save` 与降级内存会话都可导出，导出成功不改变任何存储状态。

## 错误文案

| 场景 | 文案 |
|---|---|
| 空路径（REPL 层） | `Usage: /export PATH` |
| 路径为空/含控制字符（含 NUL） | `Invalid export path` |
| 目标已存在或路径冲突 | `Export destination already exists` |
| 父目录缺失、权限/写入/同步失败 | `Export failed` |

## 为什么不是别的做法

- **不覆盖已有文件**：导出可能包含代码或私密信息，覆盖用户已有文件风险高；沿用 `create_new` 明确拒绝，需要更新导出请换新文件名或手动删除。
- **不自动创建父目录**：避免用户路径输错时在工作区外隐式制造目录树；父目录由用户准备。
- **不导出为 JSONL**：现有 JSONL 是内部会话格式，包含 `Meta`/`Pair` 与目录/模型校验，跨目录/跨机器不可直接 `--resume`；用户需要的“可读导出”用固定 Markdown 更直接，也避免承诺可回导格式。
- **不写工具参数/结果**：`Pair` 本来只保存工具名与短状态摘要，且不带工具正文；导出保持同样隐私边界，不额外扩大落盘内容。
- **放在 `session::export`**：路径校验、新建防覆盖、写失败清理集中在存储模块，REPL 只解析路径和打印结果，便于单测与后续 CLI 复用。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/session.rs` | 新增 `pub fn export(path, id, pairs)`：路径校验、`create_new`、Markdown 生成、写/同步失败清理；Rust 单测 | `session::export`(374)、`export_writes_transcript_and_rejects_invalid_paths`(865) |
| `src/repl.rs` | `/export` 分支（解析原始路径、空路径用法提示、成功/失败输出）；`HELP` 与 `/help` 文案 | `/export`(507) |
| `tests/session.py` | 导出成功含空格路径/拒绝覆盖/原文件不变；空路径、缺失父目录、`--no-save` 导出与不创建 `sessions` | `test_export_writes_markdown_and_refuses_overwrite`、`test_export_usage_missing_parent_and_no_save` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.9` → `0.3.10`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Rust 单测新增 1 项（`session::tests::export_writes_transcript_and_rejects_invalid_paths`）：验证 `(new)` 头、问答正文、重复路径 `Export destination already exists`、控制字符路径 `Invalid export path`、缺失父目录 `Export failed`。
- Python 新增 2 项（`tests/session.py`，session 共 43 项）：
  - `test_export_writes_markdown_and_refuses_overwrite`：两问 → `/export export note.md`；stdout 含 `Exported 2 pairs to export note.md`；文件含 `# rcc session export`、`Session: <日志 id>`、`Pairs: 2`、两对问答正文；再次 `third` + 同路径导出 stderr 含 `Export destination already exists`、stdout 不含 `Exported`、原文件字节不变。
  - `test_export_usage_missing_parent_and_no_save`：`/export` → `Usage: /export PATH`；`/export missing/note.md` → `Export failed` 且不创建 `missing` 目录；`--no-save` 一问后 `/export memory.md` 成功，含 `Session: (new)`/`Pairs: 1`/`first`，且不创建 `sessions` 目录。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **108 单测 + 11 离线集成 = 119**，Python 各 **210**，合计 **329**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio9 network40 providers16 rules9 search6 session43 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8098/8746 = 92.59%**（`0.3.9` 为 8031/8676 = 92.57%；`session.rs` 717 行/30 未覆盖 = 95.82%，`repl.rs` 492 行/64 未覆盖 = 86.99%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.10`，`rcc.exe` **10,693,632 字节（10.20 MB）**（`0.3.9` 10,689,024 字节，+4,608 / +0.04%）。
- 真实模型：本机无可用 key，未运行 `accept_real.py`；最近真实记录仍为 `0.3.2` 的 8/8。

## 已知边界（STORE-02 残留）

- 导出为人类阅读用 Markdown，不保留 `usage`/`tools`/`result_summary`/`compressed` 等元数据，不支持回导/恢复为会话。
- 除 `Invalid export path`、`Export destination already exists` 外，父目录缺失/权限/磁盘错误统一 `Export failed`，不打印底层系统错误。
- 写失败后尽力删除半成品；删除也失败时可能留下新建文件。
- 导出先在内存拼接完整 Markdown，峰值内存约为转录两倍，未做流式写出。（`0.3.16` 已改为 `BufWriter` 分段流式写出，见 [57](57-export-streaming.md)）
- 目标必须是新文件；不自动创建父目录；`create_new` 拒绝已存在链接，但父目录本身若为链接目录不拒绝（用户显式路径，不是模型工具）。
- STORE-02 其余项（旧超限日志迁移工具、自动过期/清理/压缩归档、保存到替代路径并恢复、外改后重试恢复、部分保存尾行策略）仍未实现。
