# 82 · 取消竞态专测（CR-008 收口）

日期：2027-01-01 · 版本：`0.3.41` · 平台：Windows 11 x86_64 MSVC（本地实测）

[OPEN-ITEMS](OPEN-ITEMS.md) 的 CR-008 已验证模型任务启动项目快照时的 Ctrl+C 与增强终端审批取消（`test_project_scan_cancel` 在 `0.3.5` 并行扫描下持续通过），剩三个没有专测的竞态窗口：单个阻塞文件操作（Edit 提交段）、非 TTY 审批的阻塞读、只读批次执行中。本批不改产品代码：先以一次性探针定论取消信号的锁存语义，再用三个端到端专测把每个窗口的行为钉死（退出码、副作用、检查点、请求数），CR-008 至此关闭。

## 一、问题

| # | 现象（`0.3.40`） | 后果 |
|---|---|---|
| 1 | Edit 提交段（审批通过后的 apply 落盘）按设计不可抢占，但没有专测 | 把提交移进可取消 `select` 之类的回归不会被现有套件捕获 |
| 2 | 非 TTY 审批是阻塞的 stdin 读，期间到达 Ctrl+C 的行为未锁定 | 「锁存到下一个 await」的语义只存在于实现，没有回归保护 |
| 3 | 只读批次执行中已有 `select` 监听取消，e2e 未锁定 `tool.start` 后取消的退出码与请求数 | 中断时序回归无法被发现 |

## 二、行为

1. 探针先行（仓库外一次性脚本）：mock SSE 服务器 + Windows `GenerateConsoleCtrlEvent(0, 0)` 向整个控制台组发信号，四个场景证实 tokio 信号锁存成立——取消 handler 在首轮模型请求的 `select`（biased，信号优先）注册，审批阻塞读 / Edit apply 等同步段期间到达的 Ctrl+C 在下一个 `await` 交付。
2. 三个专测进 `tests/network.py`（Windows 下经 `run_isolated` 在无窗口私有控制台委托执行，并断言全程控制台窗口数为 0）：
   - `test_edit_commit_not_preemptible`：读 token → 写 token 并 flush → 立即 Ctrl+C → 退出码 130、文件已替换、`Checkpoint: rcc-` 留存、stderr 含 `Partial completion` 警告、模型请求数 2；
   - `test_nontty_approval_cancel`：读 token → Ctrl+C → 关 stdin → 退出码 130、文件不变、无检查点、请求数 2；
   - `test_readonly_exec_cancel`：8×Read 批，`RCC_LOG=trace` 等 `tool.start Read` 后 Ctrl+C → 退出码 130、请求数 1。
3. 新 helper：`send_ctrl_c`（Windows 先 `GetConsoleProcessList` 断言测试进程与 rcc 同控制台组、自身 SIGINT 置 `SIG_IGN` 再 `GenerateConsoleCtrlEvent`；POSIX 直接 `send_signal`）、`isolated_cancel`、`confirm_token`、`isolated_home`、`edit_rounds`。
4. 决策：不加 drain、不改产品代码——锁存语义符合「提交开始后保持不可抢占」的既有契约，本批只钉行为。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| 探针 token_then_cancel（写 token 后立即 Ctrl+C） | exit 130、文件已替换、检查点留存、stderr 含 `Applied` / `Checkpoint: rcc-` / `Partial completion` 警告、请求数 2 |
| 探针 approval_then_eof（Ctrl+C 后关闭 stdin） | exit 130、文件不变、无检查点、stderr `tool.end Edit error`、请求数 2 |
| 探针 cancel_during_approval_approve（Ctrl+C 后仍写 token 批准） | 与提交场景相同：落盘完整、检查点留存、exit 130 |
| 探针 read_exec_cancel（8×Read，`tool.start` 后 Ctrl+C） | exit 130、`tool.end ok/error` 混合、请求数 1 |
| 三专测首跑（中文断言） | isolated 子进程 returncode=1：cp936 locale 下 `read_text` 得到乱码（`??色` ≠ `蓝色`） |
| 三专测改 ASCII 后 | 3 tests OK（约 1.1 s，含 isolated 委托，窗口数 0） |

警告全文：`Partial completion: approved changes already applied. Check the checkpoint before retrying.`

## 四、为什么不是别的做法

- **给同步段加 drain / 提前检查待决信号**：探针显示提交完整落盘后仍以 130 退出、副作用与检查点一致，行为已符合契约；改动反而要新定义「取消是否打断已批准的提交」。
- **用真实 TTY 终端复现三窗口**：非 TTY 路径本身就是审批阻塞读的最小复现；PTY 冒烟已有独立脚本，不必在回归套件重复。
- **断言中文文件内容**：cp936 locale 下子进程侧编码不可控（首跑即失败），统一 ASCII（`one` → `two`）。
- **只断言退出码**：exit 130 区分不出「提交被打断」与「提交完成后取消」，副作用与检查点断言才是本批的价值。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `tests/network.py` | helper `send_ctrl_c` / `isolated_cancel` / `confirm_token` / `isolated_home` / `edit_rounds`；专测 `test_edit_commit_not_preemptible` / `test_nontty_approval_cancel` / `test_readonly_exec_cancel` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.40` → `0.3.41` |

产品源码零改动。

## 六、验收条件

- 三个竞态窗口各有专测，全部断言退出码 130 与副作用 / 检查点 / 请求数边界。
- 每轮门禁：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、Debug 与 Release 两轮 Python 套件、覆盖率门禁。结果记在[复核](review/86-cancel-race-tests.md)。
- CR-008 从 [OPEN-ITEMS](OPEN-ITEMS.md) 移除（关闭）。

## 七、已知边界

- Windows 信号发给整个控制台组，测试自身以 `SIG_IGN` 自保并以 `GetConsoleProcessList` 断言同组；POSIX 用 `send_signal`，由 GitHub Actions 回归。
- 锁存语义依赖 tokio 的 signal 实现与 `biased` `select` 顺序；升级 tokio 需复跑探针。
- 增强 TTY 审批中的 Esc 取消、Stop hook 与 MCP 调用中的取消不在本批范围。
- `test_readonly_exec_cancel` 的同步点依赖 `RCC_LOG=trace` 的事件行格式，事件格式变更时需同步调整。
