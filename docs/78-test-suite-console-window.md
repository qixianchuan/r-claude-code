# 78 · 测试套件不再开控制台窗口（TERM-01）

日期：2027-01-01 · 版本：`0.3.37` · 平台：Windows 11 本机（Windows Terminal 为默认终端应用）；Linux / macOS 无此机制、未改动

[75](75-windows-console-window.md) 让 rcc 自己的后台子进程不再开窗，并在已知边界里留了一条：取消类用例为了不让 Ctrl+C 打到开发者终端，故意用 `CREATE_NEW_CONSOLE` 给隔离子进程新开控制台，「仍会看到一个窗口」。实际有两处、共 **5 个用例**，每跑一轮 Python 套件就弹 5 个窗口；`verify.py` 跑两轮，一次完整门禁弹 10 个。本批把它们改掉，并补上「宿主本身没有控制台」时全部脚本的同类问题。只改测试与脚本，不改产品代码。

## 一、问题

| # | 位置 | 现象（`0.3.36`） |
|---|---|---|
| 1 | `tests/network.py` 的 `cancel_request`（`test_a08_cancel` / `test_anthropic_cancel` / `test_project_scan_cancel` / `test_mcp_cancel`）、`tests/shell.py` 的 `test_cancel_kills_process_tree` | 每个用例用 `CREATE_NEW_CONSOLE` 新开一个**带窗口**的控制台给隔离子进程 |
| 2 | `scripts/` 下会启动进程的 9 个脚本（`verify.py`、`coverage.py`、`accept_real.py`、`bench_windows.py`、`compare_java.py`、`package.py`、`review_mutants.py`、`sign_release.py`、`soak.py`） | 脚本自己没有控制台时（图形界面启动器、部分代理宿主），按 [75](75-windows-console-window.md) 的矩阵，它启动的每个进程（`cargo`、`python`、LLVM 工具）以及测试再启动的每个 rcc 都会各得一个窗口；`soak.py` 这类要反复启动 rcc 的脚本会连续弹出很多个 |
| 3 | `tests/shell.py` | 隔离子进程按脚本直接运行，依赖"脚本目录在 `sys.path` 里"；在开启 safe-path 的 Python 下 `import network` 失败，取消用例直接报错 |

## 二、行为

1. **私有控制台，没有窗口**：`tests/network.py` 新增 `run_isolated(script, test_name, timeout)`。它由一个没有控制台的启动器（`DETACHED_PROCESS`）以 `CREATE_NO_WINDOW` 启动隔离子进程，子进程因此得到一个自己的控制台，而这个控制台没有窗口——[75](75-windows-console-window.md) 实测矩阵的第三行（无控制台 + `CREATE_NO_WINDOW` → 新分配但隐藏 → 无窗口），也正是 `0.3.34` 给 rcc 子进程用的做法。Ctrl+C 仍然只送到这个控制台，碰不到开发者终端。
2. **标准流显式传下去**：启动器把自己的标准流传给隔离子进程。Python 启动子进程时若三个标准流都不指定，就不会把父进程的句柄传过去；子进程一旦得到一个新控制台，它的标准流就变成这个控制台的句柄。那样用例通过时看不出差别，失败时报错信息却会全部丢失。
3. **把"不开窗"变成断言**：两处调用都包在 `ConsoleWatch` 里，与隔离子进程的退出码一起断言（`watch.appeared == []`）。今后任何一处重新开出窗口，测试会失败，而不是悄悄弹窗。
4. **脚本在没有控制台的宿主下自行处理**：共用模块 `scripts/windowless.py` 的 `restart_hidden_console()` 检查脚本自己有没有控制台；没有时以 `CREATE_NO_WINDOW` 重启自身（同样显式传入标准流；环境变量 `RCC_RESTARTED=1` 防止二次重启），之后脚本启动的全部进程都继承这个无窗口的控制台。有控制台时（终端里）不产生任何影响。会启动进程的 9 个脚本都在启动第一个进程之前调用它；逻辑只在这一处。
5. **隔离子进程可导入同目录模块**：`tests/shell.py` 导入 `network` 之前把测试目录加入 `sys.path`。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| 5 个取消用例（本机，有控制台的终端里运行） | 全部通过；每个用例运行期间新出现的可见控制台窗口数为 **0** |
| 隔离子进程失败时 | 报错输出回到调用方（用不存在的用例名验证，调用方收到 `FAILED (errors=1)`）；窗口数 0 |
| `scripts/verify.py`，从没有控制台的宿主启动 | 完整跑通（格式、Clippy、Rust 测试、Debug 与 Release 构建、两轮 Python 套件），退出码 0；全程可见控制台窗口数 **0** |
| `scripts/coverage.py`，从没有控制台的宿主启动 | 脚本自行重启后完整跑通（插桩构建、Rust 测试、Python 套件、LLVM 报告），退出码 0；全程可见控制台窗口数 **0** |
| `scripts/bench_windows.py`、`scripts/accept_real.py`，从没有控制台的宿主启动 | 正常结束、输出照常可见（后者本机没有密钥，按设计跳过）；窗口数 **0** |
| `python scripts/coverage.py --check-only`，在终端里 | 行为不变（不触发重启） |

**修前的窗口计数没有在本机重新测量**：那需要再弹一次窗口。依据是 `CreateProcess` 文档（`CREATE_NEW_CONSOLE` 为子进程创建新控制台）、[75](75-windows-console-window.md) 矩阵的第四行（有窗口，存活约 105 ms），以及实际观察到的弹窗。

## 四、为什么不是别的做法

- **保留 `CREATE_NEW_CONSOLE`，加上 `SW_HIDE`**：本机默认终端是 Windows Terminal，隐藏标志并不可靠，仍会看到窗口。
- **取消隔离，直接在开发者的控制台里发 Ctrl+C**：信号会送到该控制台上的所有进程，正是这些用例当初要避免的。
- **给脚本里每个 `subprocess` 调用逐个加 `CREATE_NO_WINDOW`**：九个脚本共有三十余处调用，新增一处就会漏一处；重启一次覆盖全部子进程（含 LLVM 工具），改动最小。
- **每个脚本各写一份重启代码**：同一段逻辑分散九份，改一处容易漏其余八处；集中到 `scripts/windowless.py`。
- **只改 `tests/shell.py` 那一处**：`tests/network.py` 的 4 个取消用例是同一种写法，必须一起改才闭合。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `tests/network.py` | 新增 `run_isolated`（显式传标准流）；`cancel_request` 改调它，并在 `ConsoleWatch` 中断言窗口列表为空 |
| `tests/shell.py` | `test_cancel_kills_process_tree` 同上；导入 `network` 之前插入测试目录 |
| `scripts/windowless.py` | 新增 `restart_hidden_console()`：无控制台时一次性重启（显式传标准流） |
| 会启动进程的 9 个脚本 | 导入之后、启动第一个进程之前调用 `restart_hidden_console()` |

## 六、验收条件

- 5 个取消用例通过，且每个用例断言运行期间没有可见控制台窗口；隔离子进程失败时调用方拿得到它的报错输出。
- 9 个脚本在终端里行为不变；从没有控制台的宿主启动时正常结束、输出照常可见，全程窗口计数为 0。

## 七、已知边界

- **无桌面会话观察不到窗口**：服务或无交互桌面的 CI 里 `EnumWindows` 返回空，窗口断言会因"没有窗口"而通过，这条回归在那种环境下是弱化的（与 [75](75-windows-console-window.md) 同）。
- **宿主自己启动 `python` 时的窗口不归脚本管**：宿主若用普通方式启动它，出现的那个窗口属于宿主；脚本只保证自己之后启动的进程不再各自开窗。不经脚本直接运行 `cargo test`、`python -m unittest` 或 rcc 时同理。
- **`cargo test` 里两个 Rust 隔离用例未改**：`src/session.rs` 的 `isolated_resume_contract` / `save_retry_contract` 依赖继承测试进程的控制台输出（见 [75](75-windows-console-window.md)），保持原样。
- **9 个脚本中只有 3 个从无控制台宿主实测过**（`verify.py`、`coverage.py`、`bench_windows.py`）外加按设计跳过的 `accept_real.py`；其余 5 个只做了语法检查与"调用先于第一个进程"的静态核对。窗口断言也只在本机验证过。
