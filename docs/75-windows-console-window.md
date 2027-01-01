# 75 · Windows 控制台窗口：后台子进程不再闪窗

日期：2027-01-01 · 版本：`0.3.34`（分支基于 `0.3.30`，合并后随补丁版本发布）· 平台：Windows 11 本机（Windows Terminal 为默认终端应用）；Linux / macOS 无此机制、未改动

在 Windows 上 rcc 会「一执行命令就闪一个黑窗」。本批先定性、再定位、最后只改创建标志：结论是**程序自身子系统没问题，问题在后台子进程创建时没带 `CREATE_NO_WINDOW`**。五个进程创建点各自补上隐藏窗口标志，不改子系统、不改 stdio、不加依赖。

## 现象与归因

**结论**：闪的不是 rcc 自己，是 rcc 起的每一个后台子进程。

- `rcc` 是 console 子系统程序（`Cargo.toml` 没有 `windows_subsystem="windows"`），这对交互式终端应用是必需的：crossterm 原始模式、`editor::supported()` 的 `is_terminal()` 判定都依赖真实控制台。它只在「调用方明确要求新控制台」时才出现窗口，不会「每执行一条命令闪一下」。
- 真正的来源是 `std::process::Command` / `CreateProcessW` 的 `creation_flags = 0`：控制台子进程在**父进程没有控制台时**（宿主用管道 + `DETACHED_PROCESS` 拉起 rcc，IDE / agent 宿主 / 计划任务常见）会**给自己分配一个新控制台**，Windows 就把这个控制台显示成一个窗口。窗口存活≈100 ms，就是「一闪而过」。
- 控制台**有**的时候不会闪：子进程直接继承父控制台，不分配新的（实测见下表第一行）。

**判断依据（Windows 语义实测，与 rcc 无关的最小矩阵）**：用一个 GUI 子系统探针（自身无控制台）按不同 `creation_flags` 创建 `cmd → 探针`，探针回报 `GetConsoleWindow` / `GetConsoleProcessList`，同时用 `EnumWindows` 每 15 ms 轮询可见控制台窗口：

| 父进程 | 创建标志 | 子进程控制台 | 可见窗口 |
|---|---|---|---|
| 有控制台（终端里） | `0` | 继承（进程列表 = 2，窗口句柄 = 父的） | 无 |
| 无控制台 | `0` | **新分配**（`GetConsoleWindow` 非 0） | **有，存活 105–150 ms** |
| 无控制台 | `CREATE_NO_WINDOW` | 新分配但**隐藏**（窗口句柄 0） | 无 |
| 无控制台 | `CREATE_NEW_CONSOLE` | 新分配 | 有，105 ms |

本机 `Windows Terminal` 是默认终端应用，所以看到的是「Windows Terminal 窗口一闪」；默认终端仍是经典 conhost 的机器上，同一处分配显示为经典黑色控制台窗口——根因相同。

## 最短复现路径

```text
# 1) 一个「没有控制台」的宿主：Python 从终端里用 DETACHED_PROCESS 拉起 rcc
subprocess.Popen([rcc, '-p', 'run', '--root', DIR, '--allow-shell', '--rules', RULES],
                 stdin=DEVNULL, stdout=PIPE, creationflags=subprocess.DETACHED_PROCESS)
#    模型侧用 tests/network.py 的 loopback mock 回一条 Shell 调用即可，rules 里 allow 掉审批
# 2) 同时用 EnumWindows 每 10 ms 统计新出现的可见控制台窗口
# 3) 对照：同样一回合，但 rcc 直接在终端里跑
```

结果：终端里跑 = 0 个窗口；用 `DETACHED_PROCESS` 跑 = **每条命令 1 个窗口，超时清理再多 1 个**。这条路径已固化成两条契约测试（见「测试与验收」），去掉修复后必失败。

## 实测事实

同一份 mock 回合（`--allow-shell` + rules allow，命令 `echo flash` 或 `ping -n 20 127.0.0.1`），窗口计数为「运行期间新出现的可见控制台窗口」：

| 场景 | 终端里有控制台 | 宿主无控制台（修前） | 宿主无控制台（修后） |
|---|---|---|---|
| 普通 Shell 命令 | 0 | **1**（`cmd` 新控制台） | 0 |
| Shell 超时 → `taskkill` 清进程树 | — | **4**（`cmd` 与 `taskkill` 各 1 个终端窗口 + 各 1 个 `PseudoConsoleWindow`） | 0 |
| `--sandbox`（Low 完整性 + Job Object） | 0 | 0 | 0 |
| MCP stdio 子进程（`rcc mcp list`） | — | **1**（server 进程新控制台） | 0 |

- `--sandbox` 一路修前也没窗口：低完整性子进程走 `CreateProcessAsUserW`，本机实测没有产生可见控制台窗口。仍然补上标志，理由是一致性——它同样是后台子进程，换个宿主/终端实现就可能露出来。
- 修后所有场景 0 窗口，Shell 结果、退出码、超时清理、沙箱标签降/还原行为都不变。

## 为什么不是别的做法

- **把 rcc 改成 GUI 子系统**（`windows_subsystem="windows"`）：会让交互终端整体塌掉——没有控制台就没有 raw mode、`is_terminal()` 全为 false、`-p` 的输出与审批全部走不了 crossterm；而且它也不是「每条命令闪一下」的来源，只会在宿主主动要控制台时出现 rcc 自己的窗口。
- **统一改成 `DETACHED_PROCESS`**：能消除闪窗，但子进程连隐藏控制台都没有，`GetConsoleWindow` 类的探测、conhost 生命周期语义都变；`CREATE_NO_WINDOW` 保留隐藏控制台，副作用更小。
- **不隐藏「需要交互的前台终端会话」**：本仓没有这种子进程，五个创建点全是后台——Shell 工具 stdin 恒为 `null` 或管道、stdout/stderr 恒为管道并有 100–60000 ms 上限；六位审批在 rcc 进程内由 crossterm 完成，不生进程；MCP stdio 三路都是管道；两处 `taskkill` 三路 `null`。因此不存在「隐藏后用户没法输入」的场景。
- **只改 `cmd` 一处**：`taskkill`（两个文件各一处）与 MCP server 是完全相同的创建方式，实测也各自会闪，属于同一根因，一起改才闭合。
- **在 `build_command` 里做平台无关封装**：Windows 之外没有「控制台窗口」这个概念，`creation_flags` 也是 Windows 专有 API；沿用仓库现有写法（`#[cfg(windows)]` 内联块 + `CommandExt`）改动最小。

## 实现位置（符号名为准）

先列全部进程创建点（本分支行号；`src` 全量 `Command::new` / `CreateProcess` 扫描结果，无遗漏）：

| 位置 | 创建什么 | 场景 | 处理 |
|---|---|---|---|
| `src/shell.rs:141` | `taskkill /PID … /T /F` | 超时 / 取消 / 失败后的进程树清理 | 加标志 |
| `src/shell.rs:166` | `cmd /D /S /C "…"` | Shell 工具与 Hooks 的命令本体 | 加标志 |
| `src/mcp/mod.rs:355` | 配置里的 MCP server 命令 | MCP stdio 每次 list / call | 加标志 |
| `src/mcp/mod.rs:502` | `taskkill /PID … /T /F` | MCP 子进程收尾 | 加标志 |
| `src/sandbox.rs:772` | `CreateProcessAsUserW`（低完整性令牌） | `--sandbox` 的 Windows 命令 | 加标志（修前实测未闪，补齐一致性） |
| `src/shell.rs:152` / `:174` | `kill -KILL` / `/bin/sh -c` | 仅 Unix | 不动（无控制台窗口概念） |
| `src/session.rs:646` / `:693` | `current_exe --exact` | 仅 `#[cfg(test)]` 隔离子测试 | 不动（见已知边界） |

| 文件 | 内容 |
|---|---|
| `src/shell.rs` | 新增 `pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;`（`#[cfg(windows)]`，注释写明「后台子进程一律隐藏，rcc 自己是 console 应用」）；`kill_tree` 的 `taskkill` 加 `.creation_flags(CREATE_NO_WINDOW)`；`build_command` 的 Windows 分支加 `command.creation_flags(CREATE_NO_WINDOW)`（同时覆盖 Shell 工具与 Hooks 两条调用链） |
| `src/mcp/mod.rs` | `spawn_stdio` 对 `tokio::process::Command` 加 `creation_flags(crate::shell::CREATE_NO_WINDOW)`；`kill_child` 的 `taskkill` 同样加标志 |
| `src/sandbox.rs` | `create_low_process` 的 `CreateProcessAsUserW` 标志补 `CREATE_NO_WINDOW`（低完整性沙箱命令同样是后台子进程） |
| `tests/network.py` | 新增 `console_windows()`（`EnumWindows` 按 `ConsoleWindowClass` / `CASCADIA_HOSTING_WINDOW_CLASS` 过滤可见窗口）、`ConsoleWatch` 上下文管理器（10 ms 轮询，记录 block 内新出现的窗口）、`DETACHED_PROCESS` 常量（非 Windows 也可导入） |
| `tests/shell.py` | 新增 `test_background_children_never_open_a_console_window`：`DETACHED_PROCESS` 起 rcc + rules allow + 300 ms 超时命令，一次覆盖 `cmd` 与 `taskkill` 两个创建点，断言窗口列表为空 |
| `tests/mcp_stdio.py` | 新增 `test_stdio_child_never_opens_a_console_window`：`DETACHED_PROCESS` 跑 `rcc mcp list`（非模型路径、不带审批），断言 stdio server 子进程没有窗口 |

## 测试与验收

- 回归有效性（同一份测试、同一台机器，只切换源码修复）：**去掉修复 → 两条新测试都失败**（Shell 场景 `['CASCADIA_HOSTING_WINDOW_CLASS', 'CASCADIA_HOSTING_WINDOW_CLASS']`，MCP 场景 1 个窗口）；**加回修复 → 都通过**。
- 本地 Windows（合入 `0.3.34` 后复跑）：`cargo fmt --check` 干净；`cargo clippy --locked --all-targets -- -D warnings` 干净；`cargo test --locked` 通过（Rust 122 单测 + 11 离线集成）；Python 套件 Debug 与 Release 两轮各 `Ran 229 tests ... OK`（本批新增 2 条 Windows 专属用例，Linux / macOS 自动跳过）。
- 本机实测：上表「宿主无控制台」四行在修前修后逐项复跑，窗口计数由 1 / 4 / 0 / 1 变为 0 / 0 / 0 / 0，`--sandbox` 结果首行仍为 `sandbox: job-object+low-integrity`、超时清理仍结束进程树、MCP `list` 仍输出 `demo.echo`。
- 覆盖率：合入 `0.3.34` 后重跑 `scripts/coverage.py`，LLVM 行覆盖 **9408/10163 = 92.57%**（门禁 85%）；GitHub Actions 未重跑，跨平台回归待下一轮 CI。

## 已知边界

`OPEN-ITEMS.md` 里没有这条问题（它此前未被登记），本批也不新增未结项：剩下的边界都是「设计如此」或「与既有沙箱边界同源」，记在这里备查。

- **rcc 自己的窗口不归本批管**：宿主若以 `CREATE_NEW_CONSOLE` 或普通方式拉起 rcc，出现的是 rcc 自己的控制台窗口（设计如此，交互式终端应用）。本批只保证「rcc 之后起的子进程不再各自开窗」。
- **无桌面会话观察不到窗口**：服务/无交互桌面的 CI 里 `EnumWindows` 返回空，新测试会因「没有窗口」而通过；这条回归在那种环境下是弱化的。
- **`tests/shell.py::test_cancel_kills_process_tree` 仍会看到一个窗口**：它故意用 `CREATE_NEW_CONSOLE` 起隔离子进程，以免 Ctrl+C 打到开发者终端；属测试脚手架，不是产品行为。
- **子进程不再继承 rcc 的控制台**：拿到的是自己的隐藏控制台，因此 `GetConsoleScreenBufferInfo` 之类读到的是默认 80×25，而不是终端的真实尺寸/标题。工具的 stdin/stdout 本来就都是管道，功能上无变化，但依赖控制台尺寸的命令（进度条、`more`、`pause`）输出可能不同——**未实测**这类命令。
- **两个测试专用创建点未改**：`src/session.rs` 的 `isolated_resume_contract` / `save_retry_contract` 会再起一个自己（`current_exe` + `--exact`）跑隔离子测试。它在 `#[cfg(test)]` 里、依赖继承测试进程的控制台输出，且只在 `cargo test` 期间存在，不属于产品行为，因此保持原样。
- **msys / Cygwin 程序**：它们自己分配控制台，仍可能出现窗口（与 `--sandbox` 下 msys 程序跑不起来同源）——**未实测**。
- **仅 Windows**：Linux / macOS 没有控制台窗口分配机制，未改动，回归靠既有套件；`/bin/sh` 与 `kill` 两条 Unix 创建路径同样未动。
