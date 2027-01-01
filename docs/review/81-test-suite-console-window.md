# 81 · 测试套件不再开控制台窗口复核

日期：2027-01-01 · 版本：`0.3.37` · 平台：Windows 11 本机（Windows Terminal 为默认终端应用）

对应需求：[78 · 测试套件不再开控制台窗口](../78-test-suite-console-window.md)、[75](../75-windows-console-window.md) 的已知边界。

## 一、范围

`tests/network.py`（`run_isolated`、`cancel_request`）、`tests/shell.py`（`test_cancel_kills_process_tree`、导入路径）、新增的 `scripts/windowless.py`，以及调用它的 9 个脚本。不改产品代码。

## 二、修前现象

在未改动的 `0.3.36` 上跑基线门禁，`tests/shell.py::test_cancel_kills_process_tree` 用 `CREATE_NEW_CONSOLE` 新开控制台并弹出一个窗口；在开启 safe-path 的 Python 下隔离子进程随即因 `import network` 失败而退出。`tests/network.py` 的 4 个取消用例是同一种写法。合计每轮 Python 套件 5 个窗口。

## 三、风险与决策

1. **风险：换一种控制台会改变用例验证的东西。** 决策：隔离子进程仍然拥有一个只属于自己的控制台，用例里的 `GetConsoleProcessList` 断言（控制台上只有测试进程与 rcc）和 Ctrl+C 交付方式不变，只是这个控制台没有窗口。
2. **风险：去掉窗口后，用例失败时看不到报错。** 实现期实测发现：由无控制台进程以 `CREATE_NO_WINDOW` 启动的子进程，如果不显式传入标准流，它的标准流是新控制台的句柄，输出全部丢失（一次完整的门禁运行因此没有留下任何输出）。决策：启动器与脚本的重启都显式传入标准流，并用"不存在的用例名"验证调用方拿得到 `FAILED (errors=1)`。
3. **风险：只修一处。** 决策：全仓搜索 `CREATE_NEW_CONSOLE`，两处全部改掉，并各自加上"运行期间窗口列表为空"的断言，今后再出现窗口会直接失败。
4. **风险：只处理两个门禁脚本。** 实现期又审计了 `scripts/` 下全部脚本，发现另有 7 个会启动进程的脚本没有任何窗口处理；`soak.py` 这类脚本会连续启动 rcc 上千次。决策：把重启逻辑收进共用的 `scripts/windowless.py`，9 个脚本全部调用。
5. **风险：修前窗口计数没有重新测量**（测量本身需要弹窗）。决策：以 `CreateProcess` 文档、[75](../75-windows-console-window.md) 的矩阵和实际观察到的弹窗为依据，如实标注。

## 四、实现期修正

- 脚本的重启语句最初把 `subprocess` 写成了 `coverage.py` 里不存在的名字（该文件导入为 `sp`），在"从无控制台宿主运行"的试跑中报 `NameError`，已改正；改为共用模块后不再有这类差异。
- 首次（未显式传标准流时）的 `verify.py` 运行以退出码 1 结束且没有留下输出，具体失败在哪一步已无法确认；修正后的多次完整运行均通过。

## 五、结果

- 5 个取消用例全部通过，每个用例的窗口断言为 0。
- `scripts/verify.py` 从没有控制台的宿主启动：完整跑通，退出码 0，**全程可见控制台窗口数 0**；Rust 131 单测 + 11 离线集成、Debug 与 Release 两轮各 232 个 Python 用例。
- `scripts/coverage.py`、`scripts/bench_windows.py`、`scripts/accept_real.py` 从没有控制台的宿主启动：正常结束，退出码 0，**全程可见控制台窗口数 0**，输出照常可见。
- 9 个脚本都通过语法检查，并逐个核对过"重启调用位于第一个进程启动之前"。

## 六、未实测与边界

- **修前窗口计数未测量**；无桌面会话的 CI 观察不到窗口，窗口断言在那种环境下是弱化的。
- **9 个脚本中有 5 个没有从无控制台宿主实跑**（`compare_java.py`、`package.py`、`review_mutants.py`、`sign_release.py`、`soak.py`）：它们各依赖 Java 工程、发布构建、`cargo-mutants`、签名私钥、`psutil`，只做了静态核对。
- **宿主自己启动 `python` 时的窗口不归脚本管**；`src/session.rs` 的两个 Rust 隔离用例保持原样。
- 只在本机（Windows 11，默认终端为 Windows Terminal）验证过。
