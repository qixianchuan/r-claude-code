# 22 · Shell v0（M4 第一步）

日期：2026-12-30 · 版本：`0.2.1`（后续 `0.2.2` 权限内核改动后部分行号可能后移，以符号名为准） · 平台：Windows x86_64 MSVC（实测）；Linux/macOS 仅实现分支未实测（REL-01）

对应 [21 · Harness 五轮学习](21-harness-5-rounds.md) 建议的 **L1**：先落一个最小可审批、有超时、可清理进程树的前台命令工具，不做后台任务、不做 Hooks/子代理。

> 后续变更（`0.3.53`）：一次 Shell 或 hook 命令的 stdout 与 stderr 合并读取上限为 4 MiB，超过即终止进程树并失败；Shell 返回 `Shell output exceeded 4 MiB; process tree terminated`，hook 返回 `hook output exceeded 4 MiB`，见 [94 · Shell 合并输出总量上限](94-shell-output-cap.md)。本文其余内容保留 Shell v0 快照。
> 后续变更（`0.3.59`）：`Shell` 新增可选 `stdin` 文本（≤16384 字节、无 NUL），经管道一次性写入子进程；预览在 `$ <command>` 后新增 `stdin <shown>` 行；`--sandbox` 下所有平台在打印预览前拒绝（`Shell stdin is not supported under the sandbox`）；不带 `stdin` 时 stdin 仍为 null。见 [100 · Shell 可选 stdin](100-shell-stdin.md)。

## 授权与入口

- `--allow-shell` 必须与 `--root DIR` 同用，`DIR` 先 canonicalize 且必须是目录。
- 与文件授权互斥：不能再带 `--allow-read` / `--share-project` / `--allow-edit`（错误：`--allow-shell cannot be combined with file access flags`）。可与 `--trust-rcc` 同用。
- 启用后 `Registry` 只暴露 `Shell` 一个工具（不暴露文件工具）；状态行显示 `shell:confirm`；`/skill` 展开被拒绝（`Skills unavailable with --allow-shell`）。`chat` 接受 `--allow-shell`；`/clear`、成功切模型、恢复会话会重置会话作用域，需重新带参数。

## 工具合同

| 项目 | 约定 |
|---|---|
| 参数 | `command`（必填，trim 后非空，≤4096 字节，不含 NUL）；`timeout_ms`（可选，默认 10000，范围 100..60000）；严格拒绝未知字段 |
| 调用方式 | 每轮只允许一个 `Shell` 调用；与其它工具或数量 >1 时整批 `Failed("Submit Shell alone")`，不进入审批 |
| 最后一轮 | 第 8 次模型请求提出 `Shell` 与 `Edit`/`Write` 一样返回 `BudgetExhausted`，不派发 |
| 审批 | 主线程先打印 `SHELL <root>\n$ <visible command>\ntimeout N ms` 并走 `approval::confirm` 六位确认码；拒绝不启动进程；取消映射 `Outcome::Cancelled` |
| 执行 | 工作目录为授权 root；stdin 为 null（`0.3.59` 起可带可选 `stdin` 文本），stdout/stderr 管道；默认超时 10 s，最长 60 s |
| 输出 | `exit_code: N\nstdout:\n…\nstderr:\n…`；每流最多保留 32 KiB，超出继续排空但丢弃（上限以内），并标 `[truncated: shown/total bytes]`；`0.3.53` 起 stdout+stderr 合并读取超过 4 MiB 即失败并终止进程树（不再继续排空到 EOF），正好 4 MiB 成功 |
| 退出语义 | 正常结束（包括非零 `exit_code`）返回 `Outcome::Content`；超时 `Failed("Shell timed out after N ms; process tree terminated")`；`0.3.53` 起合并输出超过 4 MiB 返回 `Failed("Shell output exceeded 4 MiB; process tree terminated")`；取消 `Outcome::Cancelled`；启动/等待失败返回明确 `Failed` |
| 超时与取消 | 轮询子进程每 10 ms 检查 `stop`；超时或取消调用 `kill_tree` 并 `wait`，再等两个输出排空线程退出，避免管道阻塞或孤儿进程 |
| 进程树清理 | Windows：`taskkill /PID <pid> /T /F`，随后 `child.kill()` + `wait()`；Unix：`/bin/sh -c` + `process_group(0)`，`kill -KILL -<pid>`，随后 `child.kill()` + `wait()` |

补充说明：

- Windows 命令通过 `cmd /D /S /C` 并以 `CommandExt::raw_arg` 传入带外层引号的原始命令串，避免 Rust 默认参数转义导致 `cmd` 把 `\"` 当作字面量；Unix 用 `/bin/sh -c <command>`。
- 审批逻辑放在 `main.rs` 进入 `interruptible` 之前，避免 worker 在 raw mode 主线程等 `editor::cancel` 时调用终端确认界面产生竞争。执行阶段才放进 `interruptible`，从而 Ctrl+C / Esc 可取消并清理进程树。
- 状态非 `Complete` 且历史中出现过已成功执行的 `Shell` 结果时，stderr 会补一条 `Partial completion: an approved Shell command already ran; review its output before retrying.`，提醒命令可能已产生副作用。

## 源码位置（当前行号）

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/shell.rs` | 进程启动、输出排空、进程树清理与单测 | `run`(127)、`build_command`(105)、`kill_tree`(80)、`drain`(59)、`Error`(15)、`Output`(22) |
| `src/lib.rs` | `Shell` 参数、`ToolInput::Shell`、`Kind::Shell`、`side_effecting()` | `Shell`(27)、`Kind::side_effecting`(64)、`try_run`(188) |
| `src/tools.rs` | schema/解析/审批/执行与单调用约束 | `parse`(57)、`Registry`(116)、`prepare_shell`(221)、`execute_shell`(240)、`batch`(261) |
| `src/permissions.rs` | `--allow-shell` 解析、互斥校验与 `shell` 字段 | `registry`(4) |
| `src/main.rs` | Shell 分支、Partial completion 提醒、USAGE | `ask`(129)、Shell 分支(207-222)、提醒(249-260)、`USAGE`(264) |
| `src/repl.rs` | chat 选项接受 `--allow-shell` | `start`(73) |
| `src/terminal.rs` | 状态行 `shell:confirm` | `status`(9) |
| `src/skills.rs` | `--allow-shell` 下禁用 `/skill` | `expand`(236) |
| `src/edit.rs` | `visible()` 改 `pub(crate)` 供预览复用 | `visible`(21) |

## 测试与验收

- Rust 单测 4 项（`src/shell.rs`）：短命令退出码与 stdout 格式；`drain` 保留 32 KiB 上限且统计总字节；阻塞命令 300 ms 超时；阻塞命令在取消旗标置位后返回 `Cancelled`（<4 s）。Rust 单测合计 44，离线集成 11（新增 `last_round_pairs_shell_without_dispatch`），Rust 合计 55。
- Python `tests/shell.py` 8 项：`--allow-shell` 缺 root/与文件模式互斥；schema/审批/结果；拒绝后命令不执行；非法参数在审批前拒绝；Shell 与其它工具混批被拒；输出 70000/40000 字节截断为 32768；超时 600 ms 清理父子进程；Ctrl+C 取消清理父子进程（Windows 独立控制台广播 `CTRL_C_EVENT`，退出码 130，两个 PID 均结束，模型仅请求 1 次）。
- Python 全量 147 项通过（debug 与 coverage 运行口径）；A11 在 Windows x86_64 MSVC 临时目录验收通过：有界退出、父子进程均结束、输出捕获受 32 KiB/流限制、管道关闭。Linux/macOS 未运行，按 REL-01 保留。

## 已知边界（SH-01）

- **默认无沙箱**：命令以当前用户权限、在授权 root 为工作目录下运行，但可读写该用户可访问的任意路径和网络；`0.3.28` 起可选 `--sandbox` 启用第一批 OS 隔离（Windows Job Object 资源/进程限制；Linux Landlock 写隔离），详见 [69 · Shell 沙箱](69-shell-sandbox.md)。
- **只支持单条前台命令**：每轮一次审批、一次执行；不流式显示中间输出，不后台运行、不保留会话、不交互输入（stdin=null；`0.3.59` 起可一次性提供可选 `stdin` 文本，仍不交互、不流式）。
- **不能与文件工具组合**：`--allow-shell` 与 `--allow-read`/`--share-project`/`--allow-edit` 互斥；模型只能看到 Shell 工具。
- **输出捕获有界**：`0.3.53` 起一次命令的 stdout+stderr 合并读取上限为 4 MiB，正好 4 MiB 成功，超过即终止进程树并返回 `Shell output exceeded 4 MiB; process tree terminated`（不返回 `exit_code` 或已保留片段）；上限以内仍持续排空到 EOF、每流只保留前 32 KiB 并标截断，内存不随输出增长。hook 同样受 4 MiB 合并上限约束（错误 `hook output exceeded 4 MiB`），既有 32 KiB 截断检查不变。
- **非零退出不映射为 `Failed`**：统一以 `exit_code: N` 的 `Outcome::Content` 返回，由模型/调用方阅读退出码；Anthropic 编码下 `is_error=false`。
- **取消/超时后的副作用不可回滚**：进程树被强制结束，但命令已做的文件或外部修改不会恢复。
- Unix 分支（`/bin/sh -c`、`process_group(0)`、`kill -KILL -<pid>`）0.3.26 起在 GitHub Actions Linux/macOS `verify.py` 实测；0.3.28 起 Linux 还测试 Landlock 写隔离。