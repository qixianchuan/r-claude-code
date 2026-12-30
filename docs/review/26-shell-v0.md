# 26 · Shell v0 复核（M4 第一步，L1）

日期：2026-12-30 · 基线：`6e53e33`（`0.2.0-dev.9`）→ 目标版本：`0.2.0-dev.10`

范围：新增 `src/shell.rs`、`tests/shell.py`，修改 `src/lib.rs`、`src/tools.rs`、`src/permissions.rs`、`src/main.rs`、`src/repl.rs`、`src/terminal.rs`、`src/skills.rs`、`src/edit.rs`、`tests/offline.rs`。按 [21 · Harness 五轮学习](../21-harness-5-rounds.md) 的 L1 路线实现最小可审批 Shell；不改其它工具与协议。

## 改前 Review（设计与风险清单）

动手前先对照现有 `try_run` / `Registry::batch` / `approval::confirm` / `interruptible` / `files::snapshot` 语义，确认以下边界再写代码：

| # | 级别 | 风险点 | 处理 |
|---|---|---|---|
| 1 | 高 | 第 8 次（预算最后一轮）派发 Shell 会在无下一轮时产生不可控副作用，与 Edit/Write 规则不一致 | `Kind::side_effecting()` 统一包含 `Edit`/`Write`/`Shell`，`try_run` 用其判断最后一轮 `BudgetExhausted`；新增 `tests/offline.rs::last_round_pairs_shell_without_dispatch` |
| 2 | 高 | `approval::confirm` 若在 `interruptible` 的 worker 线程里执行，会与主线程 raw mode 下等待 `editor::cancel` 竞争终端事件 | `main.rs` 的 Shell 分支先在主线程 `prepare_shell` 完成预览与确认，再进入 `interruptible` 执行；审批取消映射 `Outcome::Cancelled`（`tools.rs::batch` 同规则） |
| 3 | 高 | 子进程超时/取消若只杀 `cmd`/`sh`，会产生孤儿进程并占用管道，导致主进程阻塞 | `kill_tree` 在 Windows 用 `taskkill /PID <pid> /T /F`、Unix 杀进程组；两个输出流由独立线程持续排空；`stop()` 在 kill 后 `wait()`，最后 `join` 排空线程 |
| 4 | 中 | stdout/stderr 无界会撑爆内存或上下文 | 每流最多保留 32 KiB，超出继续读取计数但丢弃，截断标记 `[truncated: shown/total bytes]`；`tests/shell.py::test_output_is_bounded` 用 70,000/40,000 字节验证 |
| 5 | 中 | Shell 与文件工具混批、多个 Shell 并行会破坏“单调用审批”与副作用顺序 | `schemas()` 只暴露已允许工具；`batch` 对含 Shell 的非单调用整批 `Failed("Submit Shell alone")`；`--allow-shell` 与 `--allow-read`/`--share-project`/`--allow-edit` 互斥 |
| 6 | 中 | 技能展开可能绕过 Shell 模式（把 `/skill` 当普通提示发出） | `skills::expand` 在 `--allow-edit` 基础上同样拒绝 `--allow-shell` |
| 7 | 中 | 参数边界（空命令、超长、NUL、timeout 越界、未知字段）若到执行阶段才失败会先弹审批 | `tools::parse` 与 `prepare_shell` 双重校验（command trim 非空、≤4096 字节、无 NUL；timeout 100..60000，默认 10000）；非法参数走 `ProtocolError`（退出码 3），不显示 `Confirm` |
| 8 | 中 | `--root` 不是目录或为空时与文件模式校验不对称 | `permissions::registry` 对 `--allow-shell` 要求 `root` 存在且 canonicalize 后 `is_dir()`，否则返回 USAGE（退出码 2） |
| 9 | 低 | Shell 与 `--trust-rcc` 的关系未定义 | 允许同用（项目约定注入 + Shell 授权相互独立）；`--trust-rcc` 不能与 `--allow-edit` 的既有规则不变 |
| 10 | 低 | 非零退出码是否算 `Outcome::Failed` | v0 决定：正常完成一律 `Outcome::Content`，正文首行带 `exit_code: N`，由模型/调用方阅读；超时、取消、启动/等待失败才 `Failed`/`Cancelled`。在 22 号文档登记 |

## 改后 Review（实现检查与修复记录）

逐文件复核 diff 与行为，发现并修复的点：

1. **Windows 命令引号**（阻断级，已修）：初版 `Command::new("cmd").arg("/C").arg(command_text)` 经 Rust 默认参数转义后，带引号的可执行路径变成 `\"C:\...\python.exe\"`，`cmd` 报 `is not recognized`（`tests/shell.py::test_output_is_bounded` 复现）。改为 `cmd /D /S /C` + `CommandExt::raw_arg(format!("\"{command_text}\""))`，与 Node `child_process` 的 Windows 包装一致；Unix 保持 `/bin/sh -c` 直接传字符串。
2. **取消测试与 Windows 控制台**（测试有效性）：初版用 `CREATE_NEW_PROCESS_GROUP` + `CTRL_BREAK_EVENT`，进程以 `3221225786`（`0xC000013A`）直接终止，未进入 tokio `ctrl_c` 处理，退出码不是 130。改为参考 `tests/network.py::cancel_request` 的独立控制台模式：父测试用 `CREATE_NEW_CONSOLE` 重入 `--isolated`，子测试忽略 `SIGINT` 后向共享控制台广播 `CTRL_C_EVENT`；校验测试进程与 rcc 都在控制台进程列表、rcc 退出码 130、spawner 与 sleeper 两个 PID 均结束、mock 仅 1 次请求。
3. **审批取消映射**（中，已修）：`prepare_shell` 返回 `Err(CANCELLED)` 时，初版映射成 `Failed("Approval cancelled")` 并交给模型；改为与 Edit/Write 一致映射 `Outcome::Cancelled`，使顶层状态为取消（退出码 130）。
4. **执行层防御**（低，已修）：`execute_shell` 增加 timeout 范围复核，避免绕过 `prepare_shell` 的内部调用把非法值传给 `shell::run`。
5. **格式/静态检查**：`cargo fmt` 后 `cargo fmt --check` 通过；`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
6. **未发现新的阻塞问题**：`--allow-shell` 解析、`Registry` 装配、`try_run` 最后一轮、Partial completion 提示、`repl` 选项透传、`terminal` 状态行均与现有调用链一致；没有改动其它工具行为。

## 验证记录

| 项目 | 结果 |
|---|---|
| `cargo test --offline --locked` | 44 单测（含 shell.rs 4 项）+ 11 离线集成（含 `last_round_pairs_shell_without_dispatch`）通过 |
| Python 全量（debug） | 147 项通过（139 + `tests/shell.py` 8 项）；`tests/shell.py` 单独 8 项通过 |
| LLVM 行覆盖 | `python scripts/coverage.py`：3854/4265 = **90.36%**（门禁 85%）；`shell.rs` 161 行中 7 行未覆盖（95.65%） |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc.exe --version` = `0.2.0-dev.10`；体积 9.18 MB |
| `python scripts/verify.py` | 格式、严格 Clippy、Rust 55 项、Debug 147 项、Release 147 项全部通过 |
| A11（Windows） | 超时 600 ms 与 Ctrl+C 取消均清理父子进程、输出 32 KiB/流截断、管道关闭；Linux/macOS 未运行（REL-01） |

> 说明：本轮多次整套 Python 回归期间，既有 `tests/network.py` 子进程偶发 4 秒超时（`test_r11_help` / `test_r12_configuration`）；单跑 `tests.network` 与单独用例均通过，且这些用例发生在 Shell 测试之前、不经过 Shell 代码路径；随后整套 `verify.py`（Debug + Release 各 147 项）通过。偶发失败已如实记录，未修改既有测试超时参数。

## 结论

Shell v0 在 Windows x86_64 上按 L1 最小合同落地：显式授权、单调用审批、有界输出、默认 10 s/上限 60 s 超时、Ctrl+C 取消与进程树清理均通过测试；无沙箱、仅前台单命令、Unix 未实测等边界写入 [22 · Shell v0](../22-shell-v0.md) 与 [OPEN-ITEMS](../OPEN-ITEMS.md) SH-01。后续 L2–L7 尚未开始。