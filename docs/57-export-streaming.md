# 57 · `/export` 流式写出（STORE-02 第四批）

日期：2026-12-31 · 版本：`0.3.16` · 平台：Windows x86_64 MSVC（实测）

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **STORE-02** 剩余项“导出格式不可回导/不支持流式写出”中的流式写出部分。原先 `session::export` 先在内存拼接完整 Markdown 字符串再一次 `write_all`，峰值内存约为转录两倍；本批改为 `BufWriter` 分段写入，输出字节与错误语义保持不变。

## 行为

- `session::export(path, id, pairs)` 在 `create_new` 成功后，用 `BufWriter::new(&mut file)` 逐段写入：
  - 头部 `# rcc session export\n\nSession: {id}\nPairs: {n}\n`
  - 每对追加 `\n## Question N\n\n{question}\n\n### Answer N\n\n{answer}\n`
  - 最后 `flush`，`drop(writer)` 后 `file.sync_all()`
- 输出内容与 `0.3.10`–`0.3.15` 逐字节一致；路径校验、`Invalid export path`、`Export destination already exists`、`Export failed` 及失败删除新建文件的语义不变。
- 不新增依赖；不改变 `/export` 命令、`--no-save`/降级会话导出行为，不触碰会话 JSONL/状态目录。

## 为什么不是别的做法

- **不引入新依赖/异步 IO**：导出是同步单线程 REPL 命令，标准库 `BufWriter<&mut File>` 足够；不需要额外 crate。
- **不保留部分导出**：流式写出若中途失败仍删除新建文件并返回 `Export failed`，避免留下半截 Markdown；与“只写新文件/失败清理”保持一致。
- **不改格式**：仍是人读 Markdown，不可回导；本批只解决内存峰值与系统调用次数。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/session.rs` | `export` 改为 `BufWriter` 分段 `write!`，`flush`/`drop`/`sync_all`，失败清理不变 | `session::export`(399)、`BufWriter`(414) |
| `tests/session.py` / `session.rs` 单测 | 既有导出成功/拒绝覆盖/非法路径测试不修改，作为格式回归守护 | `test_export_writes_markdown_and_refuses_overwrite`、`test_export_usage_missing_parent_and_no_save`、`export_writes_transcript_and_rejects_invalid_paths` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.15` → `0.3.16`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- 既有 Rust 单测 `export_writes_transcript_and_rejects_invalid_paths` 通过（`(new)` 头、问答正文、重复路径、控制字符路径、缺失父目录错误）。
- 既有 Python `test_export_writes_markdown_and_refuses_overwrite`、`test_export_usage_missing_parent_and_no_save` 通过（含空格路径、两对问答、重复路径原文件不变、空路径/缺失父目录、`--no-save` `(new)` 且不建 `sessions`）。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **108 单测 + 11 离线集成 = 119**，Python 各 **215**，合计 **334**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio10 network40 providers16 rules10 search6 session46 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8254/8915 = 92.59%**（`0.3.15` 为 8252/8911 = 92.60%；`session.rs` 740 行/34 未覆盖 = 95.41%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.16`，`rcc.exe` **10,761,728 字节（10.26 MB）**（`0.3.15` 10,758,656 字节，+3,072 / +0.03%）。
- 真实模型：Moonshot 余额 0，Anthropic 真实 `R2` 返回 HTTP 429；最近真实通过记录仍为 OpenAI `0.3.2` 的 8/8。

## 已知边界（STORE-02 残留）

- 仍为人类阅读 Markdown，不可回导为会话；不保留 usage/tools/元数据。
- 写失败统一 `Export failed` 不打印底层错误；删除半成品失败时可能残留新建文件。
- 未新增逐字节 golden 对比或大文件性能基准；格式一致性由既有断言/单测守护。
- STORE-02 其余项（旧超限日志迁移工具、自动过期/压缩归档、保存到替代路径并恢复、导出格式可回导、降级期间原日志外改后重试恢复、部分保存尾行策略、检查点写失败策略）仍未实现。
