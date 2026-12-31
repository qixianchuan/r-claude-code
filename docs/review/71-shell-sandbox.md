# 71 · Shell 沙箱第一批复核（SH-01：Windows Job Object / Linux Landlock）

日期：2026-12-31 · 版本：`0.3.28` · 平台：Windows x86_64 MSVC（本地实测）+ GitHub Actions Linux/macOS（CI）

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **SH-01**：Shell v0 只有单条前台命令、审批、超时/取消和进程树清理，没有 OS 沙箱。本批新增 opt-in 的 `--sandbox`，先落 Windows Job Object 与 Linux Landlock 写隔离；不改默认 Shell 行为，不引入新依赖。

## 改前评审

### 范围

- `src/sandbox.rs`：平台沙箱抽象；Windows Job Object（`KILL_ON_JOB_CLOSE`、活动进程上限 32、作业内存 512 MiB、`CREATE_SUSPENDED` + `AssignProcessToJobObject` + `NtResumeProcess`）；Linux Landlock 写权限规则（按 ABI 1/2/3 组合权限，`PR_SET_NO_NEW_PRIVS` + `landlock_restrict_self`）；其他平台 Unsupported。
- `src/shell.rs`：`run_sandboxed`、`run_inner` 统一沙箱/非沙箱路径、超时/取消先 `Sandbox::terminate`、输出增加可选 `sandbox:` 首行。
- `src/tools.rs` / `src/permissions.rs` / `src/terminal.rs` / `src/repl.rs` / `src/main.rs` / `src/hooks.rs`：`--sandbox` 解析与校验（必须搭配 `--allow-shell`；不支持的平台在构造 Registry 时拒绝）、审批预览、状态行 `shell:sandbox`、USAGE、hooks 错误匹配。
- `tests/shell.py` 增加 4 项；Rust 增加 2 项及按平台 cfg 的 Landlock/unsupported 测试。
- `Cargo.toml` / `Cargo.lock`：`0.3.27` → `0.3.28`；文档同步。

### 决策

1. **显式 opt-in**：`--sandbox` 默认关闭，避免破坏现有 Shell 行为与测试；启用后审批预览和结果首行都显示实际强制机制（`job-object` / `landlock`）。
2. **先做可验证的两端**：Windows 先做 Job Object 资源/进程隔离（无需重写 CreateProcess 与 AppContainer）；Linux 先做 Landlock 写隔离（只 handle 写类权限，不处理读取/执行）；两者都不做网络限制，避免半成品网络过滤造成误判。
3. **无新依赖**：通过 `unsafe extern` 调 Win32/ntdll 与 Linux syscall；保持离线 `Cargo.lock` 可构建。
4. **fail-closed**：不支持的平台在 Registry 阶段拒绝；Linux Landlock 探测失败在 prepare 阶段返回 `SandboxUnavailable`，Windows Job 分配/恢复失败终止并等待子进程返回 `SandboxFailed`，不会退化为无沙箱运行。
5. **Windows 启动无竞态**：`CREATE_SUSPENDED` 后先分配 Job 再 `NtResumeProcess`，避免“子进程先运行再分配”的逃逸窗口。
6. **测试平台分层**：Windows 用内存炸弹验证 512 MiB Job 限制与超时清理；Linux 用 root 外写文件验证 Landlock；macOS 验证拒绝 `--sandbox`；Linux/macOS 不支持的沙箱测试用 cfg/跳过处理，不伪造平台能力。

### 风险

1. **Landlock 细节**：syscall 号、`O_PATH` 常量、`struct landlock_path_beneath_attr` packed 布局或 kernel ABI 差异可能导致 Linux CI 失败；本地 Windows 无法提前验证，需要以 GitHub Actions 实际结果为准，失败则修。
2. **嵌套 Job**：部分受限环境禁止嵌套 Job，`AssignProcessToJobObject` 失败时测试会暴露；此时按设计 fail-closed。
3. **内存限制测试稳定性**：640 MiB Python `bytearray` 在 512 MiB Job 限制下应快速 `MemoryError`；若测试超时需检查子进程是否卡在页面提交。
4. **覆盖率**：新增 FFI 错误分支多，未覆盖分支会拉低覆盖率；本批实测 92.44%，仍高于 85% 门槛。
5. **语义误解**：Windows Job Object 不是文件系统沙箱、Linux Landlock 不是网络沙箱；文档与 OPEN-ITEMS 明确列为 SH-01 剩余。

### 验收口径

- 默认无 `--sandbox` 的全部既有 339+ 测试行为不变；`--sandbox` 仅与 `--allow-shell` 同用。
- Windows 真实验证内存上限/进程清理/预览/结果首行；Linux 由 CI 验证 Landlock 写阻止；macOS 拒绝。
- 本地 `verify.py`/`coverage.py` 通过；版本 `0.3.28` 回填；feat + docs 英文提交，按纪律先 Gitee 后 GitHub。

## 改后复核

日期：2026-12-31 · 基线 `bbb4d72b`（`0.3.27`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| 默认行为 | 未加 `--sandbox` 时走原 `shell::run`，输出无 `sandbox:` 首行；既有 Shell 测试全部通过 |
| 标志契约 | `--sandbox` 缺 `--allow-shell` 退出码 2；`--allow-shell --sandbox --allow-read` 退出码 2；macOS 平台在 Registry 阶段拒绝（CI 验证） |
| Windows Job Object | 审批预览含 `sandbox: job-object`；正常命令返回 `sandbox: job-object` 首行；`bytearray(640 MiB)` 触发 `MemoryError`、`exit_code: 1`；超时清理进程树通过；`NtResumeProcess` 启动路径已由真实执行覆盖 |
| Linux Landlock | Rust 单测与 Python 测试覆盖 root 内写入成功、root 外写入被拒绝（`outside=blocked`）；由 GitHub Actions Ubuntu 实际运行（结果回填见下） |
| macOS | `--sandbox` 退出码 2 且 stderr 含 `Shell sandbox is not supported`；`sandbox_is_unsupported_elsewhere` 按 cfg 运行 |
| 本地 Windows 验证 | `verify.py` 通过：Rust **110 单测 + 11 离线集成 = 121**；Python **224**（`shell.py` 13 项）；合计 **345**；Debug/Release 两轮通过 |
| 覆盖率 | `coverage.py`：**8598/9301 = 92.44%**（门槛 85% 通过）；`sandbox.rs` 89.25%、`shell.rs` 94.68%、`permissions.rs` 96.56% |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` = `0.3.28`；`rcc.exe` **10,706,944 字节（10.21 MB）**（`0.3.27` 10,777,600，减少 70,656 字节） |
| 文档同步 | 新增 `docs/69-shell-sandbox.md`；同步 README、README.en、OPEN-ITEMS、路线图、验收、实施计划、源码导读、文档索引、review 索引与 docs/22 |
| GitHub Actions | run [52951545988](https://github.com/qixianchuan/r-claude-code/actions/runs/52951545988)（head `9e25beff`）成功：Ubuntu `verify` 与 macOS `verify` 均通过；Ubuntu Landlock 单测 `sandbox_landlock_blocks_writes_outside_root` 与 Python 写隔离通过，覆盖率 **8586/9295 = 92.37%**；macOS `sandbox_is_unsupported_elsewhere` 与 `--sandbox` 拒绝路径通过。首轮 run `52950181643` 因非 Windows clippy（`MEMORY_LIMIT_BYTES`/`ACTIVE_PROCESS_LIMIT`/`Error::Failed` 未使用、Linux `open` 签名）失败，修复后重跑通过 |

### 结论

本地 Windows 与既有回归无阻塞；Linux Landlock 与 macOS 拒绝路径已由 GitHub Actions run `52951545988` 双平台通过（Ubuntu 覆盖率 8586/9295 = 92.37%）。首轮 run `52950181643` 暴露的跨平台 clippy 问题已用 `9e25beff` 修复，详见上表。SH-01 仍为部分落地：Windows AppContainer/文件写隔离、Linux seccomp/网络限制、macOS 沙箱、后台/流式/组合文件授权等保留在 OPEN-ITEMS。

### 实测输出

- 本地 `verify.py`：Rust 110 单测 + 11 离线集成；Python Debug/Release 各 `Ran 224 tests ... OK`；`rcc --version` = `rcc 0.3.28`；`Length 10706944`。
- 本地 `coverage.py`：`Coverage gate passed: 8598/9301 lines; required 85.0%`；TOTAL 行覆盖 92.44%。
- GitHub Actions：run `52951545988`（`9e25beff`）Ubuntu/macOS 双平台成功；Ubuntu LLVM 行覆盖 `8586/9295 = 92.37%`；Rust 110 + 11、Python 224 全部通过；Linux Landlock 与 macOS unsupported 测试均通过。
