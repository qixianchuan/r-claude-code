# 53 · 会话导出 `/export`（STORE-02 第一批）

日期：2026-12-31 · 版本：`0.3.10` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **STORE-02** 剩余项“保存到替代路径/导出”。现有会话只自动写入 `%LOCALAPPDATA%/.rcc/sessions/*.jsonl`（其他系统 `$HOME/.rcc/sessions`），用户无法把当前问答导出为可读文本；降级为内存会话时也只能 `/save` 回原日志或 `/clear`。本批新增显式 REPL 命令 `/export PATH`，把当前内存中的全部问答以 Markdown 导出到**新文件**。

## 背景与目标

- 命令由用户显式发起，不改变自动落盘、`/save` 重试、`--no-save` 会话语义，也不修改原 JSONL。
- 导出内容只用当前 `Session.pairs`（已成功的完整问答），包含会话 id（新建/未保存为 `(new)`）、问答总数与每对问答正文；不写工具参数/结果（`Pair` 本来也只有工具名与短状态摘要，本批不导出元数据）。
- 输出文件必须是**尚不存在的新文件**：使用 `create_new(true)` 防止覆盖已有文件或跟随符号链接；不自动创建父目录；写失败时尽力删除半成品并返回 `Export failed`。

## 决策

1. **入口 `/export PATH`**：复用 `/export` 后原始文本（`trim` 后整段作为路径），允许路径含空格；空路径打印 `Usage: /export PATH`；不引入引号解析/命令替换。
2. **Markdown 结构固定且最少**：首行 `# rcc session export`，随后 `Session: <id>`、`Pairs: <n>`，每对问答用 `## Question N` / `### Answer N` 分节；不额外写时间戳，避免测试与输出不确定性。
3. **实现放在 `session::export`**：路径校验、`create_new`、写文件与失败清理集中在 `session.rs`，返回静态错误字符串，供 REPL 统一打印；成功由 REPL 打印 `Exported N pairs to <path>`（经 `print_safe` 去控制字符）。
4. **不改变存储不变量**：`--no-save` 仍不创建会话日志，但允许导出现有内存问答；降级状态也可导出；导出不推进 `persisted`、不解除 `save_failed`、不写 `sessions` 目录。
5. **错误口径**：路径为空或含 NUL/控制字符 → `Invalid export path`；目标已存在（含链接）→ `Export destination already exists`；其它创建/写入/同步失败 → `Export failed`（尽力删除已创建文件）。

## 范围

- `src/session.rs`：新增 `pub fn export(path: &str, id: &str, pairs: &[Pair]) -> Result<()>`。
- `src/repl.rs`：`/export` 命令分支、`HELP` 与 `/help` 文案。
- `tests/session.py`：导出成功/路径含空格/拒绝覆盖/非法路径与缺失父目录/`--no-save` 导出。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.9` → `0.3.10`。
- 文档：新增设计文档与复核文档，同步 README、docs/README、review/00-index、OPEN-ITEMS、02/03/19/41 等指标与命令计数（16 → 17）。

## 风险

1. **覆盖/链接风险**：`create_new` 在 Windows/POSIX 都不覆盖已有文件或符号链接；已存在时返回 `Export destination already exists`；不自动建父目录，避免隐式创建目录树。
2. **路径注入/控制字符**：命令是本地用户输入，不是模型工具；路径只传给文件系统，不经过 shell；打印成功消息前用 `print_safe` 过滤控制字符。
3. **大文件/部分写失败**：导出内容来自内存 `pairs`（会话本身受 16 MiB / 100,000 对限制）；写失败或 `sync_all` 失败后删除新建文件，若删除也失败可能留下半成品（仅用户指定路径，不触碰状态目录）。
4. **导出与并发修改**：导出发生在单线程 REPL 内；并发外部进程修改被导出目标不会发生（目标必须不存在），原会话日志不被读取/写入。
5. **格式稳定性**：Markdown 格式仅用于人类阅读，不是可回导格式；不含 YAML front matter/额外元数据，后续如需可加新命令/新版本。

## 验收口径

- `/export PATH` 成功：stdout 含 `Exported N pairs to PATH`，新文件包含 `# rcc session export`、`Session: <id>`、`Pairs: N` 与全部问答正文；路径含空格可用。
- 再次导出到同一路径：stderr 含 `Export destination already exists`，原文件字节不变。
- 空路径：stderr 含 `Usage: /export PATH`；缺失父目录：`Export failed` 且不创建目录；含控制字符/NUL：`Invalid export path`（由 Rust 单测或 Python 覆盖，Python 输入含 NUL 可能受限，至少空路径与缺失父目录）。
- `--no-save` 会话可导出：`Session: (new)`，不生成 `sessions/*.jsonl`；降级内存会话导出不影响降级状态。
- `verify.py` Debug/Release、`coverage.py`、版本 `0.3.10`、真实模型未重跑（本机无 key）按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/session.rs`：
  - 新增 `pub fn export(path: &str, id: &str, pairs: &[Pair]) -> Result<()>`（374）：拒绝空路径或含控制字符的路径（`Invalid export path`）；`OpenOptions::create_new(true)` 新建文件，已存在（含链接/目录冲突）返回 `Export destination already exists`，其它打开错误返回 `Export failed`；输出固定 Markdown 头 `# rcc session export`、`Session: <id>`、`Pairs: <n>` 和按序 `## Question N` / `### Answer N`；`write_all` + `sync_all` 失败后删除新建文件并返回 `Export failed`。
  - 未读取/写入 `sessions` 状态目录，不改变 `Log`/`persisted`/`save_failed`、`Session::remember_with_meta`、`retry_save` 等存储路径。
  - Rust 单测新增 `export_writes_transcript_and_rejects_invalid_paths`（865）：验证 `(new)` 会话头、问答正文、重复路径、控制字符路径、缺失父目录错误。
- `src/repl.rs`：
  - `/export`（507）使用 `/export` 后原始文本 `trim` 作为路径（支持含空格路径），空路径打印 `Usage: /export PATH`；成功经 `print_safe` 打印 `Exported N pairs to <PATH>`，失败打印静态错误；`HELP` 与 `/help` 增加 `/export PATH` 说明。
  - 分支不触碰 `compact`/`summary`/`pending_usage`/文件权限/模型请求；位于 `/history` 与 `/usage` 附近，不影响 `/save`、`/resume` 等既有命令。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **108 单测（+1）+ 11 离线集成 = 119**，Python 各 **210（+2，session 43）**，合计 **329**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8098/8746 = 92.59%**（`0.3.9` 为 8031/8676 = 92.57%；session.rs 717 行/30 未覆盖=95.82%，repl.rs 492 行/64 未覆盖=86.99%）；Release `rcc 0.3.10` **10,693,632 字节（10.20 MB）**，较 `0.3.9` 10,689,024 字节 +4,608 字节（+0.04%）。
- **回环明细**：
  - `test_export_writes_markdown_and_refuses_overwrite`（`tests/session.py`）：两问后 `/export export note.md`，stdout 含 `Exported 2 pairs to export note.md`；文件含 `# rcc session export`、`Session: <日志 id>`、`Pairs: 2`、`## Question 1` / `first`、`### Answer 1` / `蓝色`、`## Question 2` / `second`；再次 `third` + 同路径导出时 stderr 含 `Export destination already exists`、stdout 不含 `Exported`、原文件字节不变。
  - `test_export_usage_missing_parent_and_no_save`：`/export` 空路径输出 `Usage: /export PATH`；`/export missing/note.md` 输出 `Export failed` 且不创建 `missing` 目录；`--no-save` 一问后 `/export memory.md` 成功，内容 `Session: (new)`/`Pairs: 1`/`first`，且未创建 `sessions` 目录。
  - 既有 session 测试（恢复/列表/保存失败降级/`/save` 重试/摘要/溢出/预算等）全部通过。
- **验收对照**：显式 `/export PATH` 只写新文件、拒绝覆盖/链接、不建父目录、不触碰原 JSONL/降级状态；路径含空格可用；`--no-save` 可用；帮助与命令计数（16→17）同步；版本 `0.3.10` 纯数字递增。

## 非阻塞观察

1. **导出格式不可回导**：Markdown 仅面向人读/分享，不保留 `usage`/`tools`/`result_summary`/`compressed` 等元数据，也没有 JSONL 导入；本批不承诺可恢复为会话。
2. **错误区分有限**：除 `Invalid export path`、`Export destination already exists` 外，父目录缺失、权限不足、磁盘满等统一显示 `Export failed`；用户需自行检查路径/磁盘（未打印底层系统错误，避免路径信息泄露到稳定文案之外）。
3. **写入失败清理边界**：`write_all`/`sync_all` 失败会尽力 `remove_file`；若删除也失败（权限突变/占用）可能留下半成品文件；不触碰状态目录，只影响用户指定路径。
4. **大转录内存副本**：导出先在内存拼完整 Markdown 字符串（上限受会话 16 MiB / 100,000 对约束），峰值内存约为转录两倍；未做流式写出。
5. **符号链接/权限**：`create_new` 拒绝已存在链接，但父目录本身若由用户指向链接目录不会被拒绝（用户显式输入路径，不是模型工具）；导出文件继承进程默认权限/ACL。

## 结论

**通过，可提交。** `0.3.10` 为 STORE-02 剩余项补上显式 `/export PATH`：把当前内存问答以固定 Markdown 导出到新文件，`create_new` 拒绝覆盖和链接，不修改原会话日志、`--no-save` 与降级状态，空路径/缺失父目录/重复导出都有明确错误且不覆盖。Rust 108 单测 + 11 离线集成与 Python 210 项测试全绿，LLVM 行覆盖 92.59%，版本 `0.3.10` 纯数字递增；可回导格式、错误细分与流式写出列为非阻塞观察。

