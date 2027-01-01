# 69 · Shell 沙箱第一批：Windows Job Object 与 Linux Landlock 写隔离（SH-01）

日期：2026-12-31 · 版本：`0.3.28` · 平台：Windows x86_64 MSVC（本地实测）+ GitHub Actions Linux/macOS（CI）

`SH-01` 的第一步：给 Shell 增加显式 opt-in 的 OS 级隔离。此前的 [22 · Shell v0](22-shell-v0.md) 只有前台单命令、审批、超时/取消与进程树清理，没有任何沙箱；本批新增 `--sandbox`，在不改变默认行为的前提下，把命令交给 OS 限制。`--sandbox` 不是完整安全边界（见“边界”），它是 M4 的第一批基础。Windows 侧的文件写隔离由第二批补上，见 [70 · 低完整性写隔离](70-low-integrity-sandbox.md)（结果首行名字自 `0.3.29` 起为 `job-object+low-integrity`）。

## 授权与入口

- 新 CLI 标志 `--sandbox`，必须与 `--allow-shell` 同用；单独使用报 `--sandbox requires --allow-shell`（退出码 2）。
- `--allow-shell` 原有的文件工具互斥规则不变；`--sandbox` 不引入新的权限组合。
- 平台能力在构造 `Registry` 时检查：Windows / Linux 支持；macOS 及其他平台直接拒绝 `Shell sandbox is not supported on this platform`（退出码 2，不联网、不进入审批）。
- 启用后：
  - 审批预览在 `timeout N ms` 后追加 `sandbox: job-object`（Windows）或 `sandbox: landlock`（Linux）。
  - 执行结果首行追加 `sandbox: <name>`，其余 `exit_code` / `stdout` / `stderr` 格式不变。
  - 交互状态行显示 `shell:sandbox`（原先为 `shell:confirm`）。
- `--sandbox` 关闭（默认）时，Shell 工具、审批、输出格式与 `0.3.27` 完全一致。

## Windows：Job Object

- 创建 Job Object：`CreateJobObjectW`，以 `SetInformationJobObject(JobObjectExtendedLimitInformation)` 设置：
  - `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`：句柄关闭或进程退出时清理剩余后代；
  - `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` = `32`；
  - `JOB_OBJECT_LIMIT_JOB_MEMORY` = `512 MiB`。
- 启动无竞态：子进程以 `CREATE_SUSPENDED` 创建，`AssignProcessToJobObject` 成功后才用 `NtResumeProcess` 恢复；Job 分配或恢复失败则终止/等待子进程并返回 `SandboxFailed`（fail-closed，不执行命令逻辑）。
- 超时/取消：`TerminateJobObject` 先于既有 `kill_tree` 执行；`Drop` 关闭 Job 句柄，`KILL_ON_JOB_CLOSE` 再清理残留后代。
- 限制：Job Object 只提供进程数与作业内存上限及清理语义；**不限制文件系统写入、读取或网络**（AppContainer / 受限令牌仍属后续批次）。

## Linux：Landlock 写隔离

- 通过原始 syscall 调用 Landlock（无新增依赖，离线构建可用）：
  - `landlock_create_ruleset(NULL, 0, LANDLOCK_CREATE_RULESET_VERSION)` 探测 ABI；< 1 返回 `SandboxUnavailable`，执行阶段以 `Shell sandbox is not supported on this platform` 拒绝（fail-closed）。
  - 只 handle 写类权限：`WRITE_FILE`、`REMOVE_DIR`、`REMOVE_FILE`、`MAKE_CHAR/DIR/REG/SOCK/FIFO/BLOCK/SYM`；ABI ≥ 2 追加 `REFER`，ABI ≥ 3 追加 `TRUNCATE`。
  - 只对授权 root 添加 `LANDLOCK_RULE_PATH_BENEATH` 允许规则：root 内可写；root 外写入被内核拒绝（`EACCES`）。不 handle 读/执行权限，读与执行保持原样；**不限制网络**（seccomp 网络过滤属后续批次）。
  - ruleset fd 在父进程创建后继承给子进程；`pre_exec` 依次执行 `prctl(PR_SET_NO_NEW_PRIVS, 1)`、`landlock_restrict_self`、关闭 fd。父进程副本由 `File` 析构关闭。
- 边界：Linux 内核需支持 Landlock ABI 1（5.13+）；旧内核或禁用 Landlock 时执行前失败，不会退化为无沙箱运行。`/tmp` 不在允许范围，命令临时文件应放在授权 root 内。

## macOS / 其他平台

- `Sandbox::supported()` 返回 false；`--sandbox` 在 `Registry` 构造阶段被拒绝；`sandbox::prepare` 也返回 `Unavailable`，双层 fail-closed。

## 源码位置（符号名为准）

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/sandbox.rs` | 平台沙箱抽象与实现（Windows Job Object / Linux Landlock / 其他 Unsupported） | `Sandbox::supported`、`name`、`prepare`、`configure_command`、`attach`、`terminate` |
| `src/shell.rs` | 沙箱接入执行流程、超时/取消清理、输出首行 | `run_sandboxed`、`run_inner`、`stop`、`Output::format` |
| `src/tools.rs` | `Registry.sandbox`、审批预览、执行选择与错误映射 | `prepare_shell`、`execute_shell` |
| `src/permissions.rs` | `--sandbox` 解析、依赖 `--allow-shell` 与平台支持校验 | `registry` |
| `src/terminal.rs` | 交互状态行 `shell:sandbox` | `status` |
| `src/main.rs` | `mod sandbox`、USAGE 更新 | `USAGE` |
| `src/repl.rs` | chat 接受 `--sandbox` | `start` |
| `src/hooks.rs` | 保持 hooks 走无沙箱执行（`run_with_env_input`），补全 `Error` 匹配 | `run_hook` |

## 测试与验收

- Rust 单测新增 2 项：`sandbox_job_object_runs_and_reports`（Windows）、`sandbox_flag_requires_shell_and_platform_support`；Linux 专有 `sandbox_landlock_blocks_writes_outside_root`、macOS 专有 `sandbox_is_unsupported_elsewhere` 按 `cfg` 在对应平台运行。Rust 单测 **110**，离线集成 **11**，Rust 合计 **121**（`0.3.27` 为 108 + 11 = 119）。
- Python `tests/shell.py` 新增 4 项（共 **13**）：`--sandbox` 缺 `--allow-shell`/与文件模式互斥；Windows 审批预览与执行（`sandbox: job-object`）、Linux 写隔离（`sandbox: landlock`，root 外写入 `outside=blocked`）、macOS 拒绝；Windows Job 内存上限（640 MiB 分配触发 `MemoryError`/`exit_code: 1`）；沙箱超时杀进程树。Python 全量 **224**，总测试 **345**。
- 本地 Windows（`0.3.28`）：`verify.py` 通过（Debug/Release 各 `Ran 224 tests ... OK`）；`coverage.py` 通过，LLVM 行覆盖 **8598/9301 = 92.44%**（`sandbox.rs` 89.25%、`shell.rs` 94.68%、`permissions.rs` 96.56%）；Release `rcc.exe` **10,706,944 字节（10.21 MB）**，`rcc --version` = `rcc 0.3.28`。
- Linux/macOS：由 GitHub Actions run `52951545988`（`ubuntu-latest` / `macos-latest`）验证通过；Ubuntu LLVM 行覆盖 **8586/9295 = 92.37%**，macOS 拒绝路径通过。详见 [71 · 复核](review/71-shell-sandbox.md)。

## 边界（仍属 SH-01 后续）

- Windows 只有 Job Object 的资源/进程清理，不含文件系统写隔离、读隔离、网络限制与 AppContainer。
- Linux 只有 Landlock 写隔离，不含读取隔离、网络限制与 seccomp；`/tmp` 不可写（`0.3.30` 起经 `TMPDIR` 重定向绕开，见 [71](71-linux-sandbox-tmpdir.md)）；Landlock ABI 1+ 才支持。
- macOS 不支持沙箱（拒绝 `--sandbox`），不是完整跨平台安全边界。
- 仍只支持单条前台命令，不能与文件工具组合，stdin 为 null，不流式、不后台；输出仍每流 32 KiB、超时仍 100..60000 ms。
- hooks 继续使用既有 `run_with_env_input`（无沙箱）；沙箱子代理/组合文件授权未做。
- 超时/取消后的命令副作用不可回滚；Job Object 在嵌套 Job 限制环境中可能分配失败（此时 fail-closed）。
