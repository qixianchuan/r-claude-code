# 48 · 搜索并行化复核（L11）

日期：2026-12-31 · 版本：`0.3.5` · 基线：`170ca55`（`0.3.4`） · 平台：Windows x86_64 MSVC

对应需求：[46 · 搜索并行化](../46-search-parallel.md)、[41 · 路线图](../41-roadmap.md) L11、[45 · 工具描述能力化复核](45-tool-descriptions.md) 观察 2。

## 改前评审

- **范围**：`src/files.rs` 并行扫描/规则缓存/原子计数/取消与排序；`src/search.rs` 提取 4 个常量；`src/tools.rs` 使用 `files::LIMIT` 与描述守卫；`Cargo.toml` / `Cargo.lock` 版本 `0.3.4` → `0.3.5`；测试与文档。不改协议、工具 schema、权限规则和搜索输出格式。
- **目标拆解**：`Scan::visit` → `WalkBuilder::build_parallel()`；`Files` 按 key 排序保证确定性；取消映射到 `WalkState::Quit`；`seen` 改原子；`search.rs` 的 200 / 100 / 200 / 32000 与 `files::LIMIT` 提常量并纳入工具描述守卫；同 corpus 扫描时间 ≥4×；输出与串行版逐字节一致；取消与 `.gitignore` 规则栈测试通过。
- **风险 1：`WalkBuilder` 默认过滤语义与现有安全契约不一致**。库默认隐藏、父级 `.gitignore`、`.ignore`、全局/本地 exclude 全开，且对坏/链接/超大 `.gitignore` 不保证本项目要求的整批 `SCAN_ERR` 闭合。决策：`.standard_filters(false)` 关闭所有内置过滤器，`follow_links(false)`、`max_filesize(None)`；用自定义 `filter_entry` 完整复刻原顺序过滤，目录被拒即不进队列/不读取子目录。
- **风险 2：`.gitignore` 规则栈在并行线程中无法共享可变栈**。串行版靠 `rules: Vec<Gitignore>` 入栈/出栈，按深度回溯；并行回调无目录离开事件。决策：以目录路径为键缓存 `Arc<Gitignore>`（`RwLock<HashMap<PathBuf, Arc<Gitignore>>>`），子目录规则在父条目过滤时、且仅在父规则放行后加载，再入队；匹配时沿父链由深到浅查缓存，首个非 `None` 决定忽略/白名单，完全等价的“最深规则优先 + whitelist 遮蔽外层”；非空规则才缓存，`has_rules` 原子布标做无规则快速路径。
- **风险 3：遍历顺序不确定导致输出漂移或预算错误不一致**。决策：成功项只收集 `(key, text)`，结束时按 key 排序后收进 `BTreeMap`（本来有序，显式排序把一致性钉在扫描层）；预算用 `seen` / `bytes` / `count` 原子，超 50,000 遍历项 / 16 MiB / 10,000 文件统一 `FULL`（触发文件不保证固定，但失败语义一致）；错误用 `AtomicU8` 首错获胜，任何错误都返回 `Err` 不返回部分快照。
- **风险 4：`project_until` 的取消回调不是 `Sync`**。现有签名为 `&dyn Fn() -> bool`，不能直接捕获进 `WalkBuilder` 的 `'static` filter。决策：保持公开签名不变；`project_until` 在 `std::thread::scope` 中启动扫描线程，主线程用 `mpsc::recv_timeout(1ms)` 轮询回调并置 `Scan.cancel`，工作线程的 `keep`/`visit` 检查后返回 `false`/`WalkState::Quit`，收尾再查一次；用 channel 通知完成避免固定休眠拖慢扫描。
- **风险 5：目录深度与 `seen` 计数语义偏移**。决策：`keep` 在遍历每个条目时原子自增 `seen`（含会被隐藏/忽略/链接过滤掉的条目，对齐原串行 `read_dir` 循环的计数位置）；目录深度用 `entry.depth() >= 64` 报 `FULL`（root 为 0，第 64 层目录即触发，目录内文件不触发），用 `scan_depth_limit_matches_64_rule_stack` 单测钉住 63 层成功、64 层失败。
- **风险 6：线程过多反而退化**。预研实测本机 20 逻辑核：默认 `WalkBuilder` 自动线程（12 路）扫描 133 ms，仅 2.48×；8 路 75 ms，4.4×；12/16/20 均明显变慢。决策：线程数取 `available_parallelism().min(8)`（最少 4 路兜底），并在文档/已知边界中说明这是本机实测选择；不增加环境变量或公开调参入口。
- **风险 7：常量提取改变行为或描述守卫漏项**。决策：`search.rs` 常量仅替换内联字面量，不改截断/片段语义；`files::LIMIT` 同时供 `tools::valid_text` 使用；`tools.rs` 描述守卫用 `div_ceil(1024)` 把 `OUTPUT_LIMIT=32000` 映射到文案中的 “32 KiB”，并断言 `LIMIT/1024` 出现在 `READ`/`WRITE`/`WRITE_CONTENT`。
- **风险 8：性能验收口径歧义**。CLI 端到端含 Python 子进程启动约 37–42 ms（`--version` 中位数），会稀释扫描倍率。决策：验收以同一 release 构建、同一 corpus、临时直调旧/新 `files::project` 的新旧交替中位数为主（扫描阶段），同时记录 CLI 端到端作为边界；三组 corpus（4–16.5 MB）都要 ≥4×。

## 改后复核

- `src/files.rs`：
  - 常量：`LIMIT` 公开为 `pub(crate)`（18），`MAX_SCAN_THREADS=8`（27），`SEEN_LIMIT=50_000`、`BYTE_BUDGET=16*1024*1024`、`FILE_BUDGET=10_000`、`MAX_RULE_DEPTH=64`，错误码常量与 `SCAN_ERR` / `FULL` / `SCAN_CANCELLED` 文案保留。
  - `project_until`（71）：`canonicalize` → 取消预检 → `is_dir` 检查 → 根 `.gitignore` 预加载 → `thread::scope` 扫描工作线程 + 主线程 `recv_timeout(1ms)` 轮询取消 → join；签名未变。
  - `load_rules`（108）：与原串行同款 `symlink_metadata` + `linked` + `is_file` + `len <= LIMIT` + `builder.add` 错误检查；`set_rules` 仅缓存非空规则并置 `has_rules`（Release/Acquire）；`ignored` 无规则快速返回，否则沿父链查 `RwLock<HashMap<PathBuf, Arc<Gitignore>>>`，首个非 `None` 返回 `is_ignore()`。
  - `keep`（206）：按原串行顺序做取消/错误短路、`seen` 原子自增、文件名检查、`entry.metadata()`（Windows 复用 `WalkBuilder` 已取元数据）链接/属性检查、固定目录跳过、`ignored`、目录深度 64 检查与加载规则、文件 `is_file`/`LIMIT`/密钥文件过滤。过滤掉的目录/文件不进入队列，验证过链接、点文件、构建目录不会读取子内容。
  - `visit`（278）：取消/错误检查后只处理深度 >0 且非目录的条目；`File::open().take(LIMIT+1)` 读入并保留超限跳过；`decode` 原样复用；`bytes` 与 `count` 原子更新后分别检查 16 MiB 与 10,000；`strip_prefix` + `/` 规范化 key，推入共享 `Vec` on error 置 `ERROR_SAFE`。
  - `walk`（338）：`WalkBuilder::new(root).standard_filters(false).follow_links(false).max_filesize(None).threads(min(available_parallelism, 8)).filter_entry(...)` 后 `build_parallel().run(...)`；结束时再查 cancel，`outcome()?` 映射错误，按 key 排序构造 `BTreeMap`。
  - 单测 4 项（`mod tests` 405 起）：并行过滤/编码/顺序、立即取消、`.gitignore` 超限与目录类型拒绝、63/64 层深度边界，全部通过。
- `src/search.rs`：新增 `pub(crate) const GLOB_LIMIT=200 / GREP_LIMIT=100 / SNIPPET_CHARS=200 / OUTPUT_LIMIT=32000`（6–9），`cancellable_filtered` 的 4 处内联数字与片段 `take(200)` 全部引用常量，输出格式/截断计数不变；`search.rs` 单测仍通过。
- `src/tools.rs`：`valid_text` 改用 `crate::files::LIMIT as usize`（151）；描述守卫新增 `GLOB_LIMIT` / `GREP_LIMIT` / `SNIPPET_CHARS` / `OUTPUT_LIMIT.div_ceil(1024)` / `files::LIMIT / 1024` 对五条工具描述的断言（968 起），`descriptions_are_capability_oriented_and_bounded` 通过。
- 版本：`Cargo.toml` / `Cargo.lock` 更新为 `0.3.5`；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- **一致性验证**：`0.3.4` 基线与 `0.3.5` 在含嵌套 `.gitignore`/白名单、隐藏/构建/密钥文件、>64 KiB 与 64 KiB 边界、UTF-8 BOM/UTF-16 LE/BE、NUL/坏 UTF-8、Windows Junction 的 parity corpus 上运行五条命令（`glob '**/*'`、`glob '*.rs'`、`grep '^fn example'`、`grep '.'`、`glob '['`），退出码、stdout、stderr 逐字节一致。
- **性能验证**：
  - 直调 `files::project`（release，同一 corpus，新旧交错进程各 20 个样本取中位数）：2000 文件/4,096,000 字节 **248.5 → 56.0 ms（4.44×）**；5000 文件/10,240,000 字节 **607.0 → 147.0 ms（4.13×）**；2500 文件/16,500,000 字节 **336.5 → 74.0 ms（4.55×）**，三组均 ≥4×。
  - CLI 端到端（Python `subprocess` 9 次中位数，16.5 MB corpus）：`glob '**/*.rs'` 376.0 → 101.1 ms（3.72×）、`grep '^fn example'` 383.5 → 115.9 ms（3.31×）、`glob '*.missing'` 425.2 → 115.4 ms（3.68×）；差异来自约 37–42 ms 的固定子进程启动开销，扫描阶段已 ≥4×，口径写入 [46](../46-search-parallel.md)。
  - 线程曲线（临时 scanbench，20 逻辑核，16.5 MB corpus）：1 路 ~230–270 ms、6 路 ~86 ms、8 路 ~74–77 ms（最终中位数 74 ms）、自动 12 路 ~133 ms；据此封顶 8 路。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **99 单测（+4）+ 11 离线集成 = 110**，Python 各 **198**，合计 **308**；`tests/search.py` 6 项与 `test_project_scan_cancel` 通过多次；`python scripts/coverage.py` **7606/8226 = 92.46%**（门限 85%）；Release `rcc 0.3.5` **10,632,192 字节（10.14 MB）**，较 `0.3.4` 10,410,496 字节 +221,696（+2.13%）。
- **验收对照**：`WalkBuilder::build_parallel()` 与 `filter_entry`/visitor 落地；`Files` 排序由 `sort_by` + `BTreeMap` 保证；取消映射 `WalkState::Quit` 且有立即取消、Ctrl+C 回环测试；`seen`/`bytes`/`count` 均原子；`search.rs` 四常量与 `files::LIMIT` 接入工具描述守卫；同 corpus 扫描三组 ≥4×；输出五命令逐字节一致；嵌套 `.gitignore` 与白名单测试通过。

## 非阻塞观察

1. **CLI 端到端倍率受启动开销稀释**：Python 测得的 `--version` 中位数为旧 37.3 ms / 新 41.9 ms；CLI 墙钟比值约 3.3–3.7×，而扫描阶段为 4.13–4.55×。验收按“扫描时间”口径记录两者，未通过隐藏启动开销来夸大端到端倍率。
2. **线程上限 8 是硬件相关经验值**：本机 20 逻辑核 12 路回退约 1.8×（133 vs 74–77 ms）；换到别的 CPU/存储可能出现不同最优值。当前没有 `RCC_SCAN_THREADS` 之类公开调参入口，后续如需可加自动基准或环境变量（需同步文档/测试）。
3. **并行错误触发点不保证确定性**：预算超限时具体由哪个文件触发 `FULL` 取决于线程调度；失败字符串一致且不返回部分快照，成功扫描输出确定性由排序保证。
4. **`.gitignore` 变化/TOCTOU 与串行版同级**：元数据校验与 `GitignoreBuilder::add` 读取之间仍可能被外部替换，未新增文件锁；目录规则在本次扫描内缓存，扫描中修改 `.gitignore` 可能不同目录看到不同版本，与串行版同属无锁读取边界。
5. **取消响应上限**：主线程每 1 ms 轮询回调；`WalkBuilder` 读取单个目录时先收集条目，极大目录内部取消可能延迟到该目录生成阶段结束；既有的并发扫描 Ctrl+C 回环用例通过（<2 s）。
6. **内存与覆盖变化**：快照仍全量驻留内存并受 16 MiB/10,000 文件/50,000 项上限约束；覆盖率从 92.60% 略降到 92.46%，主因新增并行分支（事件循环/线程错误分支/取消路径）未全被回环触发，仍高于 85% 门限。
7. **真实模型未重跑**：本机无可用 key；`0.3.5` 只改扫描实现与常量守卫，未触碰协议/工具 schema，最近真实模型记录仍为 `0.3.2` 的 8/8；有 key 时可补一次 `accept_real.py`。
8. **体积变化**：10,410,496 → 10,632,192 字节（+221,696，约 +2.13%），来自并行扫描/规则缓存/错误处理代码与 `WalkBuilder` 使用路径，未逐项归因；不做性能归因结论。

## 结论

**通过，可提交。** `WalkBuilder::build_parallel()` + 自定义过滤/规则缓存保持了既有过滤、`.gitignore` 规则栈、深度/预算/错误闭合语义与输出排序；取消映射到 `WalkState::Quit` 且保持公开回调签名；三组同 corpus 扫描实测 4.13–4.55×，五条 CLI 命令输出与 `0.3.4` 逐字节一致；`search.rs` 四常量与 `files::LIMIT` 已纳入工具描述守卫；308 项测试与覆盖率门限全绿。线程上限、CLI 启动开销与并行预算触发点列为非阻塞观察。
