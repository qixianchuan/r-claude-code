# 86 · 取消竞态专测复核

日期：2027-01-01 · 版本：`0.3.41` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[82 · 取消竞态专测](../82-cancel-race-tests.md)、[OPEN-ITEMS · CR-008](../OPEN-ITEMS.md)。

## 一、范围

`tests/network.py`：helper `send_ctrl_c` / `isolated_cancel` / `confirm_token` / `isolated_home` / `edit_rounds` 与三专测 `test_edit_commit_not_preemptible` / `test_nontty_approval_cancel` / `test_readonly_exec_cancel`；`Cargo.toml` / `Cargo.lock` 版本 `0.3.41`。产品源码零改动；取消路径实现、退出码映射（`Status::Cancelled` → 130）与错误文本语义不变。

## 二、修前失败样本

本批为纯测试批，产品行为修前修后相同；「修前失败样本」是覆盖缺口本身——三个竞态窗口（Edit 提交段、非 TTY 审批阻塞读、只读批次执行中）在 `0.3.40` 上没有任何端到端断言，把提交移进可取消 `select` 这类回归只能靠人工探针发现。三个新专测在 `0.3.40` 代码上即应通过（钉住的是现状），其后任何破坏锁存语义或副作用边界的改动都会使其失败。

## 三、风险与决策

1. **风险：竞态专测不稳定。** 信号到达时机天然有抖动。决策：断言退出码与副作用边界而不是精确时序；同步点用确定事件——审批场景等 stderr 的 `Confirm \d{6}` 行、只读场景等 `RCC_LOG=trace` 的 `tool.start Read` 行；Windows 下经 `run_isolated` 在无窗口私有控制台委托执行并断言窗口数 0。
2. **风险：测试进程自己收到 Ctrl+C。** `GenerateConsoleCtrlEvent(0, 0)` 发给整个控制台组。决策：发送前 `GetConsoleProcessList` 断言组内恰为测试进程与 rcc 两个进程，随后把测试进程的 SIGINT 处理置 `SIG_IGN`。
3. **风险：cp936 locale 编码误读。** 首跑 isolated 子进程 returncode=1：中文内容 `read_text` 得到乱码（`??色` ≠ `蓝色`）。决策：三测统一 ASCII（`one` → `two`）。
4. **决策：不顺手修锁存。** 探针证实提交完整落盘后仍以 130 退出，符合「提交开始后保持不可抢占」的契约；加 drain 会引入「取消是否打断已批准提交」的新语义，超出本批范围。

## 四、实现期修正

首跑失败一处：isolated 子进程 returncode=1，根因是中文断言内容在 cp936 locale 下被误读；探针（全 ASCII）同期全过佐证判断。改为全 ASCII 断言并预建 `a.txt`（内容 `one` 加换行）后，3 个专测单跑 OK（约 1.1 s，含 isolated 委托，窗口数 0）。

## 五、结果

- `python scripts/verify.py`：格式、严格 Clippy、Rust 测试全部通过；Debug 与 Release 两轮 Python 套件各 `Ran 237 tests ... OK`。
- Rust **135 单测**（不变）+ **11** 离线集成 = **146**；Python **237**（+3：三个取消竞态专测），合计 **383**。
- `python scripts/coverage.py`：LLVM 行覆盖 **9779/10536 = 92.82%**（门禁 85%）。
- Release `rcc 0.3.41`，**10,835,456 字节（10.33 MiB）**（`0.3.40` 为 10,833,920）。

## 六、未实测与边界

- 增强 TTY 审批中的 Esc 取消、Stop hook 与 MCP 调用中的取消不在本批范围。
- POSIX 路径（`send_signal`）由 GitHub Actions 回归；`isolated_cancel` 委托仅 Windows。
- 锁存语义依赖 tokio 的 signal 实现与 `biased` `select` 顺序；升级 tokio 需复跑探针。
- `test_readonly_exec_cancel` 的同步点依赖 `RCC_LOG=trace` 的事件行格式。
