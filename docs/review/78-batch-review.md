# 78 · 三轮批次集中审查（`0.3.31`–`0.3.33`）

日期：2027-01-01 · 范围：`0.3.31`（[72](../72-windows-output-codepage.md)）/ `0.3.32`（[73](../73-prune-lock-reclaim.md)）/ `0.3.33`（[74](../74-audit-failure-message.md)）· 基线：`71ce845`（`0.3.30`）· 平台：Windows x86_64 MSVC（本地实测）

三轮各自已有复核：[75](75-windows-output-codepage.md) / [76](76-prune-lock-reclaim.md) / [77](77-audit-failure-message.md)。本篇是三轮做完后的**集中审查**：跑完整门禁、按文件与行号列出问题、给出严重程度与修改建议，并给出后续几轮的具体做法。

## 一、完整验证

| 项目 | 命令 | 结果 |
|---|---|---|
| 格式 / 严格 Clippy / Rust 测试 | `python scripts/verify.py` | 通过：`cargo fmt --check`、`clippy --locked --all-targets -- -D warnings`、`cargo test --locked`（Rust **122** 单测 + **11** 离线集成） |
| Debug / Release 端到端 | 同上（`RCC_TEST_RELEASE=0/1`） | 两轮各 `Ran 227 tests ... OK` |
| 覆盖率门禁 | `python scripts/coverage.py` | 通过：LLVM 行覆盖 **9401/10155 = 92.58%**（`0.3.30` 为 92.50%；`shell.rs` 95.29%、`session.rs` 95.28%、`permissions.rs` 96.71%、`tools.rs` 93.77%） |
| 版本 / 体积 | `target\release\rcc.exe --version` | `rcc 0.3.33`，**10,818,048 字节（10.32 MB）** |

合计 **360** 项测试（Rust 133 + Python 227）。三轮的每轮门禁（fmt / clippy / `cargo test`）都在当轮单独跑过。

补充证据：本轮新增的 Python 用例确实能区分新旧行为——同一组 GBK 字节 `BE DC BE F8 B7 C3 CE CA` 按 UTF-8 lossy 解出 **6 个替换字符**，按 936 解出 `拒绝访问`；`0.3.31` 之前的结果就是前者。

## 二、问题清单

严重程度：**阻断**＝必须本次修；**高**＝影响正确性且改动小，下轮优先；**中**＝设计/边界问题，需先定方案；**低**＝可维护性、口径一致、观察项。

### A · `src/shell.rs`（`0.3.31` 代码页解码）

| # | 位置 | 严重程度 | 问题 | 建议 |
|---|---|---|---|---|
| A1 | `src/shell.rs:66-76` | 低 | `decode` 的文档注释只描述 Windows 行为，函数体在非 Windows 上只有 `from_utf8_lossy`；读代码时容易以为 Unix 也做代码页回退 | 注释里补一句"非 Windows 上只有 UTF-8 / lossy 两条路，Unix 管道的编码不由 rcc 决定" |
| A2 | `src/shell.rs:90-102` | 低 | `code_pages()` 每次调用都新建 `Vec` 并调三个 Win32 函数；`Output::format` 里 stdout / stderr 各调一次 | 若将来 `format` 变热点，改成 `OnceLock<[u32; 3]>` 缓存；当前每次命令两次，无实测开销 |
| A3 | `src/shell.rs:104-141` | 低 | `decode_with` 的 `i32::try_from(bytes.len())` 与两处 `<= 0` 判断在 32 KiB 上限下不可达（只被单测的极端输入触发） | 保留（防御性代码），或用 `debug_assert!` 说明不变量 |
| A4 | `src/shell.rs:80-88` | 中 | 回退链"第一个能映射每个字节的代码页就采纳"——单字节代码页（437/1252）几乎总能成功。英文系统（OEM 437）+ 子进程写 GBK 时会得到**静默乱码**而不是可见的替换字符 | 两种方向择一：①只把 CJK/多字节代码页放进回退候选（932/936/949/950），其余情况保持 lossy；②回退成功后若结果含 `?` 或不可打印比例异常，退回 lossy。做之前先补一个"437 + GBK 字节"的单测把现状固定下来 |
| A5 | `src/shell.rs:143-155` | 低 | FFI 只声明了用到的三个函数，`GetConsoleOutputCP` / `GetOEMCP` / `GetACP` 的失败值（0）已在 `code_pages()` 过滤；但没有覆盖"三个都是 0"的路径 | 加一条单测：`decode_first(&gbk, &[])` 已是 lossy 分支，等价路径已覆盖；无需改代码 |

### B · `src/session.rs`（`0.3.32` 侧车回收）

| # | 位置 | 严重程度 | 问题 | 建议 |
|---|---|---|---|---|
| B1 | `src/session.rs:447-452` | 中 | 回收无主侧车前只做 `read(true).write(true).open()`，没有像仓库其它地方那样先 `symlink_metadata` + `files::linked` 判断。今天 `remove_file` 删的是链接本身（不会删目标），但口径与 `session::open` / `audit` / `skills` 的"先查链接"不一致 | 加 `symlink_metadata` 预检：非普通文件或 `files::linked` 一律跳过；顺带覆盖"侧车被换成链接"的单测 |
| B2 | `src/session.rs:431-435` | 中 | `reclaim_orphan_locks` 把 `read_dir` 失败当成功返回，于是"清理报告成功、残留没回收"；用户没有任何提示 | 选择其一：①`read_dir` 失败返回 `Err(IO)`（与 `list()` 一致）；②保持 best-effort，但在 `prune` 输出里加计数（`reclaimed N`）。我倾向 ①，因为这属于 rcc 自己的目录，读不了就是异常 |
| B3 | `src/session.rs:408-412` | 低 | 先持锁试删、关句柄、失败再删一次；第二步与其它进程存在"解锁后到删除前"的窗口（已在 [73](../73-prune-lock-reclaim.md) 记录） | 保持现状；若要收紧，可在二次删除前重新 `try_lock` |
| B4 | `src/session.rs:422-424` | 低 | 无主侧车回收只在真实清理时做；`/sessions`、`--resume`、`--dry-run` 都不动文件（有意为之），但用户无法知道"有多少可回收" | 若要可见，给 `/sessions` 加只读统计（不删），或 `prune --dry-run` 输出 `Would reclaim N sidecars` |
| B5 | `src/session.rs:400-401` | 低 | `dir_path` 与 `lock_path` 各自调用一次 `dir()`，即每条被删会话两次环境变量 + 路径拼接 | 循环外算一次 `folder` 再拼接；纯性能微调，未测量 |

### C · `src/tools.rs` + `src/permissions.rs`（`0.3.33` 失败原因）

| # | 位置 | 严重程度 | 问题 | 建议 |
|---|---|---|---|---|
| C1 | `src/tools.rs:218-220` vs `src/tools.rs:333-340` | 中 | `denied(msg)` 里的三条错误串与 `finish` 里 `denials` 计数的 `match` 守卫重复了一遍；改一处忘另一处会让"审计说 denied、计数当普通失败" | `match` 守卫改成 `if denied(msg) \|\| msg == "Declined"`（逐字等价），把判定收敛到一个函数；同时补一条断言"`Tool denied: repeated ...` 不记 denied"的单测 |
| C2 | `src/permissions.rs:539-565` | 低 | `append_result_audit` 已有 5 个位置参数，`status` / `approval` / `message` 都是 `&str`，调用点容易搞混顺序 | 后续若要加字段，改成结构体（`ResultRecord { status, approval, message }`）或至少用 newtype；本批不动 |
| C3 | `src/permissions.rs:560` | 低 | `message` 与 `target` 同一 `audit_clamp`，可能重复出现同一路径（例如 `Read` 失败） | 可接受；若在意，可在 `message` 与 `target` 相同时省略 |
| C4 | `src/tools.rs:314-331` | 低 | `denied` / `declined` 都不写 `message`，所以"为什么拒绝"仍只能靠预检记录的 `rule_source` / `rule_match` | 这是有意边界（见 [74](../74-audit-failure-message.md)）；若要做，扩预检记录而不是结果记录 |

### D · 测试与文档

| # | 位置 | 严重程度 | 问题 | 建议 |
|---|---|---|---|---|
| D1 | `README.md`（badge / 质量行 / Numbers 表 / `rcc --version` 示例 / CI 行 / 版本历史 / 复核链接）、`README.en.md`（同项） | **阻断** | 三轮改了版本与测试数（`0.3.30` / 354 / 92.50% → `0.3.33` / 360 / 92.58%），README 仍是旧数字；仓库维护规则要求"每轮同步口径" | 本批一并改：版本号 6 处、测试数、覆盖率、`rcc --version` 示例、CI 行、补 3 条版本历史与 3 条复核链接（中英文各一套） |
| D2 | `docs/README.md:153` | **阻断** | 维护规则里"当前 `0.3.30` / 354 测试 / LLVM 行覆盖 92.50%"已过期 | 改成 `0.3.33` / 360 / 92.58% |
| D3 | `tests/session.py:162-185` | 低 | 侧车断言加在既有 `test_sessions_prune_cli` 里，失败时只能看到"1 != 2"这类计数差异，不能看出是哪条断言（侧车 or 日志） | 拆成独立用例 `test_sessions_prune_reclaims_lock_sidecars`，或给断言加消息 |
| D4 | `src/session.rs` 单测两个隔离用例 | 低 | `isolated_resume_contract` / `save_retry_contract` 仍用 `.status()`，子进程 panic 只剩退出码；本轮新用例已改 `.output()` | 统一成 `.output()` + 输出入断言消息（纯测试可维护性） |
| D5 | `tests/shell.py:506-521` | 低 | 新用例在非 936 OEM 代码页的 Windows 上 `skipTest`，等于英文 Windows 上没有端到端覆盖 | 配合 A4 的方向决定后再补：若保留全代码页回退，可加"437 机器上 GBK 字节至少不 panic"的弱断言 |
| D6 | 工作树 | 低 | 仓库根出现未跟踪的 `doc-review-2027-01-01.md`（并行任务产物，非本批文件） | 不纳入本批提交；由产生它的任务决定去留 |

## 三、结论

- **阻断项 2 条**（D1、D2，都是 README / 文档口径过期），本批已修。
- **中 4 条**（A4、B1、B2、C1）都不影响三轮已交付行为：A4 是英文代码页环境的静默乱码、B1/B2 是回收路径的健壮性与错误可见性、C1 是判定重复。四条的修法都已写明，留作后续轮次。
- **低 10 条**属于可维护性与口径一致，逐条列在上面，不做也能过门禁。
- 三轮交付行为与门禁：`verify.py` 通过、覆盖率 **92.58%**（门禁 85%）、Rust 133 + Python 227 = **360** 项、release `rcc 0.3.33` / 10.82 MB。

## 四、后续几轮怎么做（按顺序）

1. **`0.3.34` · 拒绝判定收敛（C1）**：`src/tools.rs` 把 `finish` 里 `denials` 计数的三条错误串守卫换成 `denied(msg) || msg == "Declined"`；补一条"`Tool denied: repeated …` 既不计 denied 状态、也不重置计数"的单测（现在这条只由 `match` 的顺序隐式保证）；跑 `cargo test --locked` 与 `tests/rules.py`。改动 5 行以内，是最便宜的一块。
2. **`0.3.35` · 侧车回收预检与错误可见性（B1 + B2）**：`reclaim_orphan_locks` 先 `symlink_metadata`（非普通文件 / `files::linked` 跳过），`read_dir` 失败改成 `Err(IO)`；补两条单测（侧车被换成链接 → 跳过且不动目标；目录不可读 → `prune` 返回 `Err` 且日志未删）。同一轮把 B5 的 `dir()` 提到循环外。
3. **`0.3.36` · 代码页回退策略定稿（A4）**：先补"437 + GBK 字节"的单测固定现状，再按结论改 `code_pages()`（建议只保留多字节 CJK 代码页 + 控制台代码页，其余保持 lossy），同步改 [72](../72-windows-output-codepage.md) 的实测事实表；`tests/shell.py` 的 D5 一起收。
4. **`0.3.37` · 测试可维护性（D3 + D4）**：`tests/session.py` 把侧车断言拆成独立用例；`src/session.rs` 两个隔离用例统一 `.output()` 并把子进程输出拼进断言消息。纯测试改动，无产品行为变化。
5. **发布前**：`README` 的"已知边界"与 `OPEN-ITEMS` 的 STORE-02 / SH-01 / PERM-03 三格按上述四轮的实际落地情况再对一次；`REL-01` 的 Anthropic 协议验收与 Gitee CI 核对仍与本次三轮无关，维持 OPEN。
