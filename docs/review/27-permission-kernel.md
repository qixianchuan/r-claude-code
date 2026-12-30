# 27 · 权限判定内核复核（L2）

日期：2026-12-30 · 基线：`160ec7f`（`0.2.1`）→ 目标版本：`0.2.2`

范围：`src/permissions.rs`、`src/tools.rs`、`src/main.rs`、`src/repl.rs`、`src/lib.rs`，以及 `tests/shell.py`、`tests/edit.py` 各新增 1 项端到端用例。按 [21 · Harness 五轮学习](../21-harness-5-rounds.md) 第 2 轮 D2.1–D2.3 实现权限判定内核；不改协议、上下文、会话格式与现有 CLI 参数。

## 改前 Review（设计与风险清单）

| # | 级别 | 风险点 | 处理 |
|---|---|---|---|
| 1 | 高 | `Registry::allowed` 是分散的 bool 判断，引入 `Decision` 后若遗漏 schema / invoke / modify / Shell 任一路径会出现双轨漏判 | `Policy` + `Registry::decision` 作为唯一策略来源；`schemas` 过滤 `Deny`；`invoke` / `modify` 保留 Deny 防御；`main` Shell 主线程分支与 `tools::batch` 全部走统一 `precheck` / `finish` |
| 2 | 高 | 现有测试精确断言 `Tool denied`、`Read denied`；改变拒绝文案会破坏既有契约 | 第 1–3 次 `Deny` 仍逐字返回 `Tool denied` / `Read denied`；仅第 4 次起返回带说明的 `Tool denied: repeated attempts for <Tool> on the same target after 3 denials; stop retrying this call` |
| 3 | 高 | `--allow-edit` 新建文件成功后，旧实现动态把 Write 从可用切到 Read/Edit；若 Policy 在启动时静态固化会改变后续轮次的 schema 与权限 | `Policy::set_kind` + `modify` 在 Write 成功后切换规则（移除 Write Ask，加入 Read Allow / Edit Ask）；新增 `test_agent_write_then_same_write_denied` 守护 |
| 4 | 高 | 拒绝计数需要“同工具同目标连续 3 次”，若记错键（例如 Shell 带 timeout、不同文件同名）会误封或漏封 | `DenialTracker` 键为 `(Kind, target)`：Read/Glob/Grep 用参数串、Edit/Write 用 `file_path`、Shell 用 `command`（不含 timeout）；成功/非拒绝完成清键；单测覆盖同键不同 id、不同目标、Shell 不同 timeout/命令 |
| 5 | 中 | 并行只读批次（`chunks(4)` + `thread::scope`）里做可变计数会与 `&self` 线程借用冲突 | 批次内先串行 `precheck` 决定哪些调用需要执行，再对剩余调用并行 `invoke`，最后串行 `finish` 登记结果；保持原 4 路并行与按原顺序回填 |
| 6 | 中 | 无论策略 Deny 还是审批拒绝后，模型可能在同一任务里连续重试耗尽轮数 | 3 次拒绝后第 4 次 `precheck` 直接返回重复拒绝提示、不进入审批；`tests/shell.py` 用 Shell 连续拒绝 3 次验证不再弹确认且命令未执行 |
| 7 | 中 | `rcc chat` 每问都会重建 `Registry`；若 tracker 跟着 Registry 重建，“会话内”拒绝计数会被重置 | `DenialTracker` 由 `ask` 调用方持有并与 `Registry` 交换：`-p` 用局部 tracker；`chat` 在 `repl::start` 持有并在 `/clear`、成功 `/model`、`/resume` 重置点清空 |
| 8 | 中 | 取消与拒绝混淆：Ctrl+C 取消审批不应算“拒绝”，也不应清除已有拒绝计数 | `finish` 对 `Outcome::Cancelled` / `InvalidStop` / `BudgetExhausted` 不改变计数；`Declined` 才记拒绝 |
| 9 | 低 | 规则优先级 D2.1 需要可验证的 deny > ask > allow 且无规则默认 Deny | `Policy::decide` 显式三档合并；单测覆盖 allow/ask/deny 任意组合与全局规则 `kind: None` |
| 10 | 低 | `Kind` 作为 HashMap 键需要哈希/相等 | 在 `rcc::Kind` 上增加 `Hash` 派生（无行为变化） |

## 改后 Review（实现检查与修复记录）

1. **编译期借用问题（已修，非行为）**：初版 `repl::Scope` 加 `denials` 字段并绑定后，NLL 认为 `&mut scope` 的 borrow 跨过 `/clear` 等 `scope = Scope::default()` 赋值（E0506/E0499）。改为 `Scope` 外独立 `let mut denials`，在 4 处会话重置点同步清空，编译通过且保持“会话内计数、清会话即重置”。
2. **并行只读批次借用（已修）**：`read_batch` 改为 `&mut self` 前先以 `let this: &Registry = self` 供 `thread::scope` 并行 `invoke`，scope 结束后再串行 `finish`；避免可变借用跨线程与结果顺序错位。
3. **写后权限切换（已修）**：初版 Policy 静态保存，发现 `--allow-edit` 新建文件后二次 Write 仍为 Ask（旧实现会 Deny）会改变行为；补 `Policy::set_kind` 与 `modify` 成功后的状态转换，并加 Python 端到端断言。
4. **`--trust-rcc` + `--allow-shell` 单测（已修）**：初版测试按目录是否有 `RCC.md` 分支用 `unwrap_err()`（Registry 未实现 Debug 编译失败）；改为写入 `RCC.md` 后断言 `Shell=Ask`、`Read=Deny` 且 instructions 等于文件内容。
5. **既有断言核对**：`test_r36_r37_permissions` 首次解除工具后仍得到 `Tool denied`；`test_r31_r35_project_tools` 未授权路径仍为 `Read denied`；`test_agent_read_only` 保持 `Tool denied`；`test_agent_read_first_and_single` 的单调用/先读规则未变；均通过。
6. **未发现新的阻塞问题**：`schemas` 过滤、Shell 主线程分支、denial 交换与重置逻辑静态复核无遗漏；docs/21 遗留的“双轨判定”已收敛到 `Policy` + `precheck/finish` 单入口。

## 验证记录

| 项目 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --offline --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --offline --locked` | 48 单测（含 permissions 3 项、tools 1 项新增）+ 11 离线集成通过，Rust 合计 59 |
| Python 全量（debug） | 149 项通过（`coverage.py` 口径；原 147 + shell 重复拒绝 1 + edit 写后拒绝 1）；`tests.shell`、`tests.edit` 定向用例通过 |
| Python 全量（release） | `RCC_TEST_RELEASE=1` 下 149 项通过 |
| LLVM 行覆盖 | `python scripts/coverage.py`：4141/4556 = **90.89%**（85% 门禁）；`permissions.rs` 276/278 行（99.28%） |
| `python scripts/verify.py` | 格式、严格 Clippy、Rust 59 项、Debug 149 项、Release 149 项全部通过（两处 CLI 配置测试等待上限调为 10 s 后稳定） |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` = `0.2.2`；体积 9.15 MB |

> 环境说明：本轮多次整套回归时，既有 `tests/network.py` 的 `test_r11_help` / `test_r12_configuration` 两个纯 CLI/配置断言在 4 秒子进程超时上偶发超时（单跑 0.2s 左右、覆盖率口径与 release 全量均通过）。排查后仅把这两处的等待上限从 4 s 调到 10 s（不断言弱化，仍为有界等待），使整套 `verify.py` 稳定；未改任何行为逻辑。

## 结论

L2 权限判定内核在 Windows x86_64 上完成：规则统一为 `Allow/Ask/Deny`（deny > ask > allow，无规则默认 Deny），CLI flag 等值翻译保持既有行为；会话内同工具同目标连续 3 次拒绝后直接 Deny 并给出停止重试提示。规则/拒绝计数边界登记为 `OPEN-ITEMS` 的 PERM-01。后续 L3–L7 尚未开始。