# 59 · `/export` 流式写出（STORE-02 第四批）

日期：2026-12-31 · 版本：`0.3.16` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **STORE-02** 剩余项“导出格式不可回导/不支持流式写出”中的流式写出部分。现有 `session::export` 先在内存拼接完整 Markdown 字符串（约为转录两倍峰值内存），再用一次 `write_all` 写出；会话上限 16 MiB 时峰值仍可控，但对大转录不够克制。本批改为 `BufWriter` 按头/逐对问答流式写入，保持输出字节、错误语义与文件清理不变。

## 改前评审

### 范围

- `src/session.rs`：`session::export` 改为 `BufWriter<&mut File>` 逐段 `write!`（头部 + 每对 `Question/Answer`），最后 `flush` + `drop(writer)` + `file.sync_all()`；失败仍 `drop(file)` 后尽力 `remove_file(path)` 并返回 `Export failed`。
- `tests/session.py`：既有导出测试保持不变（输出字节应与旧实现完全一致）；可补充验证导出文件内容不因流式写出改变（已有断言已覆盖）。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.15` → `0.3.16`。
- 文档：新增设计/复核，同步 README、OPEN-ITEMS、51 导出文档等。

### 决策

1. **保持逐字节输出一致**：仍写 `# rcc session export\n\nSession: {id}\nPairs: {n}\n`，每对追加 `\n## Question N\n\n{question}\n\n### Answer N\n\n{answer}\n`，仅改变写入方式。
2. **使用 `std::io::BufWriter<&mut File>`**：不新增依赖；避免每对问答多次系统调用，同时不构造完整输出字符串。
3. **错误与清理不变**：`write!`/`flush`/`sync_all` 任一失败仍删除新建文件并返回 `Export failed`；`create_new` 防覆盖/链接与路径校验不变。
4. **不承诺完整流式失败可见性**：导出失败仍删除半成品文件，不保留部分导出；调用方只需 `Export failed`。

### 风险

1. **格式回归**：手动 `write!` 与旧 `String::push_str(format!)` 的换行/顺序必须完全一致；既有测试断言头部/Question/Answer 字段，需额外人工核对空问答/多问答/特殊字符（问题/答案可含 Markdown 头部字符，原样写入不变）。
2. **借用与清理**：`BufWriter` 必须 drop 后才能 `file.sync_all()`/失败路径 `remove_file`；避免因借用未结束无法删除文件。
3. **错误路径**：`flush` 失败时 `BufWriter` 的 drop 可能忽略二次错误，统一返回 `Export failed`；`sync_all` 失败同样清理。
4. **性能**：流式写出减少峰值内存，但大转录仍逐对 `format!` 少量分配；未测吞吐基准，仅按逻辑与既有测试验收。

### 验收口径

- 既有 `test_export_writes_markdown_and_refuses_overwrite`、`test_export_usage_missing_parent_and_no_save` 与 Rust `export_writes_transcript_and_rejects_invalid_paths` 全部保持通过（输出格式一致）。
- 不新增/修改公共行为；`verify.py` Debug/Release、`coverage.py`、版本 `0.3.16` 按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/session.rs`：`export`（399）在 `create_new` 成功后以 `std::io::BufWriter::new(&mut file)` 包装文件（414），闭包（415）内逐段 `write!` 头部与每对 `Question/Answer`，最后 `flush`；`drop(writer)` 后 `file.sync_all()`；任一步失败 `drop(file)` + `fs::remove_file(path)` 并返回 `Export failed`。路径校验、`create_new` 拒绝覆盖/链接、`Export destination already exists`、Markdown 格式字节与清理语义均未改；无新增依赖。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **108 单测 + 11 离线集成 = 119**，Python 各 **215**，合计 **334**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8254/8915 = 92.59%**（`0.3.15` 为 8252/8911 = 92.60%；`session.rs` 740 行/34 未覆盖=95.41%）；Release `rcc 0.3.16` **10,761,728 字节（10.26 MB）**，较 `0.3.15` 10,758,656 字节 +3,072 字节（+0.03%）。
- **回归明细**：
  - 既有 Rust `export_writes_transcript_and_rejects_invalid_paths` 通过：证明流式输出头部 `(new)`/`Pairs: 1` 与问答正文、重复路径 `Export destination already exists`、控制字符 `Invalid export path`、缺失父目录 `Export failed` 与旧版完全一致。
  - 既有 Python `test_export_writes_markdown_and_refuses_overwrite`、`test_export_usage_missing_parent_and_no_save` 通过：含空格路径、两对问答正文/日志 id、重复导出拒绝且原文件字节不变、空路径/缺失父目录、`--no-save` 输出 `(new)` 且不建 `sessions` 均保持。
  - 其余 session/规则/全量测试无回归。
- **验收对照**：输出格式与错误语义与 `0.3.15` 一致；改为 BufWriter 分段写，不构造完整输出 String；失败清理不变。

## 非阻塞观察

1. **仍无 JSONL/可回导格式**：仅把 Markdown 写出方式改为流式，不改变“只能人读、不能导入恢复会话”的边界。
2. **错误细节**：`write!`/`flush`/`sync_all` 失败统一 `Export failed`，不打印底层错误；失败时尽力删除半成品，删除也失败可能留下新建文件。
3. **格式回归风险**：手工 `write!` 与旧 `String` 拼接顺序一致由既有单测/回环测试覆盖，但未新增逐字节 golden 文件对比；Markdown 中的正文原样写入，不转义。
4. **性能未基准**：流式写出降低峰值内存，但未做大文件吞吐/内存基准；每次仍逐对 `write!` 少量格式化。

## 结论

**通过，可提交。** `0.3.16` 把 `/export` 的输出从整串内存拼接改为 `BufWriter` 分段写入：保持 Markdown 字节、`create_new` 防覆盖/链接、错误清理与全部既有测试不变，仅降低大转录导出的峰值内存。Rust 119（108 单测 + 11 离线集成）+ Python 215 = 334 测试全绿，LLVM 行覆盖 92.59%，版本 `0.3.16` 纯数字递增；不可回导格式、错误细分与性能基准列为非阻塞观察。

