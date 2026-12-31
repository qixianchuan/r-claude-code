# 46 · 搜索并行化（L11）

日期：2026-12-31 · 版本：`0.3.5` · 平台：Windows x86_64 MSVC（实测）

对应 [41 · 路线图](41-roadmap.md) 的 L11，承接 [40 · Rust 版同机对照](40-rust-advantage.md) 的搜索并行化项与 [45 · 工具描述能力化复核](review/45-tool-descriptions.md) 观察 2。`files.rs` 的项目扫描此前是单线程手写递归 `Scan::visit`；本批改为 `ignore::WalkBuilder::build_parallel()`，保留原有安全边界、忽略规则、编码与预算语义，输出仍按 key 排序；并把 `search.rs` 的 200 / 100 / 200 / 32000 与 `files.rs` 的 `LIMIT` 提成常量、接入工具描述守卫。

## 行为

### 并行遍历

- `files::project_until(root, cancelled)` 保持原签名与返回类型。`root` 先 `canonicalize()`，取消/非目录时先返回对应错误；根 `.gitignore` 在启动线程前按既有安全检查加载。
- 使用 `ignore::WalkBuilder::new(&root)`：
  - `standard_filters(false)` 关闭库自带的 hidden / `.ignore` / `.gitignore` / 全局 / `.git/info/exclude` / 父级规则：本项目的安全语义要求逐层校验 `.gitignore` 本身（拒绝链接、非普通文件、>64 KiB 与读取错误）并精确统计 `seen` / 目录深度，不能交给库静默处理。
  - `follow_links(false)`、`max_filesize(None)`：链接与重解析点由既有 `linked()` 检查跳过，文件大小由过滤阶段按 `LIMIT` 判断。
  - 线程数为 `available_parallelism().map_or(4, |n| n.get().min(8))`；本机 20 逻辑核、实测 8 路最好（见验收口径），默认 12 路反而更慢。
- 使用 `filter_entry`（`keep`）做全部过滤与目录裁剪，使用 `build_parallel().run` 的 visitor（`visit`）读取文件内容：
  - `keep` 按原顺序执行：取消检查 → 错误短路 → `seen` 原子自增（>50,000 报 `FULL`）→ 文件名 UTF-8 检查 → 点开头/控制字符/反斜杠跳过 → 元数据/链接/重解析点/Windows 隐藏属性检查 → 固定构建目录跳过 → `.gitignore` 规则判定 → 目录深度检查（`depth >= 64` 报 `FULL`）并加载该目录规则 → 文件类型、`LIMIT`、密钥类文件名过滤。
  - 目录在 `keep` 返回 `false` 时不会被入队或读取子目录；文件也只在通过全部过滤后才进入 visitor。
  - `visit` 读取文件（`take(LIMIT + 1)` 后再次检查大小）、沿用 `decode`（UTF-8/去 BOM/UTF-16 LE/BE/拒 NUL），随后原子扣预算：解码文本 >16 MiB 或已收文件数达到 10,000 报 `FULL`；成功项推入共享 `Vec<(String, String)>`，结束时按 key 排序并收集为 `BTreeMap`。

### `.gitignore` 规则栈

- 每个被接受的目录在 `keep` 中调用 `load_rules(path)`：`rule_path.symlink_metadata()` 缺失视为空规则；链接/非普通文件/超过 `LIMIT`/读取失败/`builder.add(...).is_some()` 返回 `SCAN_ERR`（与串行 `Scan::visit` 相同）。只把非空 `Gitignore` 放进 `RwLock<HashMap<PathBuf, Arc<Gitignore>>>` 并用 `has_rules: AtomicBool` 做无规则快速路径（空规则与“无规则”匹配结果等价）。
- 判定一个条目时（`Scan::ignored`），从该条目的父目录沿 `parent()` 向上走到 root，逐个查已缓存的最深目录规则；每个 `Gitignore::matched(path, is_dir)` 若返回非 `None` 立即返回 `is_ignore()`（whitelist 结果即“不忽略”，并遮蔽更外层规则）。这等价于串行版的 `rules.iter().rev().find(|v| !v.is_none())`，同时目录规则以路径为键常驻，不需要跨线程共享可变栈。
- 目录自身规则的加载发生在父目录条目的 `ignored` 判定之后、且发生在子工作项入队之前；因此不会给被父规则忽略的目录加载坏 `.gitignore`，也不会让子目录看到未初始化的规则。

### 取消与错误

- 取消回调保持 `&dyn Fn() -> bool`（不要求 `Sync`）：`project_until` 在 `std::thread::scope` 中启动扫描工作线程，主线程用 `mpsc::recv_timeout(1ms)` 轮询回调；收到取消后置 `Scan.cancel`。扫描线程的 `keep` 返回 `false`、`visit` 返回 `WalkState::Quit`，并在线程收尾处再检查一次，最终映射为 `Err("Scan cancelled")`。`recv_timeout` 在工作线程完成时立即被唤醒，不引入固定轮询尾延迟。
- 错误码为原子 `u8`（`SCAN_ERR` / `FULL` / `SCAN_CANCELLED`），首次错误获胜；任何错误都使整个 `project_until` 失败，绝不返回部分快照。并行预算竞争下，超限时由哪个文件触发 `FULL` 不保证固定，但错误字符串与失败结果一致。

### 常量与工具描述守卫

- `files.rs`：`pub(crate) const LIMIT: u64 = 65536`，同时供 `tools.rs` 的 `valid_text` 使用。
- `search.rs`：`GLOB_LIMIT = 200`、`GREP_LIMIT = 100`、`SNIPPET_CHARS = 200`、`OUTPUT_LIMIT = 32000`，替换 `cancellable_filtered` 中的内联数字。
- `tools.rs` 的 `descriptions_are_capability_oriented_and_bounded` 增加对 `GLOB` / `GREP` / `READ` / `WRITE` / `WRITE_CONTENT` 的数字跟随断言（`GLOB_LIMIT`、`GREP_LIMIT`、`SNIPPET_CHARS`、`OUTPUT_LIMIT.div_ceil(1024)`、`LIMIT / 1024`），常量与文案不一致会直接红。

## 为什么不是别的做法

- **不用 `WalkBuilder` 自带的 `git_ignore` 处理本项目规则**：库会静默处理不可读/链接/超大 `.gitignore`，且不暴露本项目的目录深度计数、`seen` 计数和错误闭合语义；把过滤放在 `standard_filters(false)` + 自定义 `filter_entry` 才能逐条保持既有安全契约。
- **不引入并发规则栈或递归锁**：路径规则缓存 + 父链查找把串行栈变成只读查询，规则加载与子任务入队有明确的先序关系，避免数据竞争。
- **不并行化搜索本身**：`search.rs` 仍是内存快照上的串行 regex/glob 匹配；本批只兑现扫描阶段的 I/O 与解码并行化，保持既有排序、截断计数和输出格式逐字节不变。
- **不改变取消 API 为 `+ Sync`**：现有调用方和测试传入的闭包签名保持不变；用工作线程 + 主线程轮询换取兼容性与 `WalkState::Quit` 的清晰映射。
- **不设默认 12 路**：本机 20 逻辑核上 12 路实测出现明显回退，封顶 8 路是依据实测曲线做的保守选择；保留 4 路作为极小并行度机器的兜底。

## 实现位置

| 文件 | 内容 | 入口/常量 |
|---|---|---|
| `src/files.rs` | `LIMIT`、`MAX_SCAN_THREADS`、预算/错误常量；`load_rules`、`Scan` 状态与 `ignored`/`set_rules`；`keep`、`visit`、`walk`；`project_until` 线程与取消轮询 | 18、27、71、108、123、206、278、338 |
| `src/files.rs` `tests` | 并行过滤/编码/顺序、立即取消、`.gitignore` 过/目录类型拒绝、64 层目录限制 | 405 起 |
| `src/search.rs` | `GLOB_LIMIT`、`GREP_LIMIT`、`SNIPPET_CHARS`、`OUTPUT_LIMIT` 替代内联数字 | 6–9 |
| `src/tools.rs` | `valid_text` 使用 `files::LIMIT`；描述守卫增加 5 组数字断言 | 151、968 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.4` → `0.3.5`（纯数字递增） | — |
| `docs/review/48-search-parallel.md` | L11 改前 / 改后复核与性能/一致性数据 | — |

## 测试与验收

- Rust 新增 4 项单测（95 → **99**）：`parallel_scan_preserves_filtering_encoding_and_order`（嵌套 `.gitignore` + `!keep.log` 白名单、点文件、构建目录、密钥文件、UTF-16/UTF-8 BOM 与排序）、`cancelled_scan_returns_cancelled_error`、`unsafe_or_oversized_gitignore_rejects_scan`、`scan_depth_limit_matches_64_rule_stack`。离线集成 11 项不变，Rust 合计 **110**。
- Python 198 项全部通过，其中 `tests/search.py` 6 项（含嵌套忽略/白名单、链接、编码/行号、截断、预算）与 `tests/network.py::test_project_scan_cancel`（并发扫描中 Ctrl+C 取消）保持通过；合计 **99 + 11 + 198 = 308**。
- 输出一致性：用 `0.3.4` 基线与 `0.3.5` 在含嵌套 `.gitignore`、隐藏/构建/密钥文件、>64 KiB、64 KiB 边界、UTF-8 BOM/UTF-16 LE/BE、NUL/坏 UTF-8 与 Windows Junction 的同一 corpus 上对比 `glob '**/*'`、`glob '*.rs'`、`grep '^fn example'`、`grep '.'`、`glob '['` 五条命令，退出码、stdout、stderr 全部逐字节一致。
- 扫描时间（release、临时直调 `files::project`、同一 corpus、新旧交替各 20 次取中位数）：2000 文件/4,096,000 字节 **248.5 → 56.0 ms（4.44×）**；5000 文件/10,240,000 字节 **607.0 → 147.0 ms（4.13×）**；2500 文件/16,500,000 字节 **336.5 → 74.0 ms（4.55×）**；三组均 ≥4×。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **99 单测 + 11 离线集成 = 110**，Python 各 **198**，合计 **308**。
- `scripts/coverage.py` 门限通过：**7606/8226 = 92.46%**（`0.3.4` 为 7421/8014 = 92.60%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.5`，`rcc.exe` **10,632,192 字节（10.14 MB）**（`0.3.4` 10,410,496 字节，+221,696 / +2.13%）。
- 真实模型：本机无可用 key，`0.3.5` 未重跑 `accept_real.py`；最近记录仍为 `0.3.2` 的 8/8。

## 已知边界

- **线程上限是按本机实测定的**：`MAX_SCAN_THREADS = 8`；20 逻辑核的这台机器上默认 12 路出现明显回退（自动线程扫描约 133 ms，8 路约 74–77 ms），其他硬件未必是同一最优值；以后可考虑按硬件/基准自适应，当前保守封顶。
- **只并行扫描**：regex/glob 匹配仍在扫描完成后串行执行；`tests/search.py` 的端到端 CLI 时间还包含约 37–42 ms 的 Python 子进程启动开销，因此 CLI 墙钟比值低于纯扫描 4× 的验收比值。
- **大目录取消响应**：`WalkBuilder` 会先读取目录条目再回调过滤/visitor；单个超大目录内部的取消耗时受该目录 `read_dir` 收集阶段影响；跨目录的取消映射到 `WalkState::Quit`。
- **预算超限触发点不保证确定性**：并行读取时哪个文件让 `seen` / `bytes` / 文件数超过上限不固定，但结果统一为 `FULL` 错误且不返回部分快照；成功扫描的输出按 key 排序，与串行版逐字节一致。
- **快照仍在内存**：16 MiB 解码文本 / 10,000 文件 / 50,000 遍历项上限不变；大仓库流式搜索仍是后续独立设计。
