# 70 · Shell 沙箱第二批：Windows 低完整性写隔离（SH-01）

日期：2026-12-31 · 版本：`0.3.29` · 平台：Windows x86_64 MSVC（本地实测）+ GitHub Actions Linux/macOS（CI，本批不改这两个平台）

[69 · Shell 沙箱第一批](69-shell-sandbox.md)给 `--sandbox` 打了底：Windows 用 Job Object 限内存 / 进程数并保证清理，Linux 用 Landlock 把写入限制在授权 root 内。但 Windows 侧**没有任何文件系统限制**——命令可以改写用户目录、注册表配置文件、任何当前用户能写的地方。本批补上这一块：Windows 的 `--sandbox` 命令改在 **Low 完整性级别**运行，授权 root 之外的所有写入被内核拒绝（Mandatory Integrity Control 的 no-write-up），读取不受影响。不需要管理员权限，不新增依赖。

## 行为

- **启动**：`CreateRestrictedToken(DISABLE_MAX_PRIVILEGE)` 从自身令牌派生一个只保留 `SeChangeNotifyPrivilege` 的主令牌，`SetTokenInformation(TokenIntegrityLevel)` 降到 Low；`CreateProcessAsUserW` 以 `CREATE_SUSPENDED` 创建 `cmd /D /S /C "<命令>"`，只通过句柄列表（`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`）继承三个标准句柄（stdin = `NUL`，stdout / stderr = 管道），然后沿用第一批的流程：入 Job Object → `NtResumeProcess`。低完整性随令牌传给所有后代。
- **授权 root 的标签**：每个问题的第一条沙箱命令执行前读取 root 的强制标签（`GetNamedSecurityInfoW(LABEL_SECURITY_INFORMATION)`）——
  - 无标签或 Medium：设为 `Low(NW)(OI)(CI)`（`SetNamedSecurityInfoW`），Windows 自动把可继承标签传播到**现有**后代（不需要自己遍历）；
  - 已经是 `Low(NW)(OI)(CI)`：复用，不重设、不还原（无法区分是用户设的还是上次被强杀留下的）；
  - Untrusted / High / System / Protected / 未知或读不出来：拒绝，`Cannot enforce shell sandbox`（fail-closed，命令不运行）。
  原 ACE 原样记录，`Registry` 析构时（每个问题结束）原样还原。rcc 被强杀则残留 Low 标签：无害（Medium 进程照常读写）。
- **TEMP / TMP**：子进程环境里的 `TEMP` / `TMP` 指到 `<root>\.rcc-sandbox-tmp`（标签设好后创建，继承 Low）。没有这一条，`link.exe`、Python `tempfile`、npm 都会因为写不了 `%LOCALAPPDATA%\Temp` 而失败。该目录是 rcc 的保留名：`Registry` 析构时整个移除；上次会话被强杀留下的残留在下次接管时复用、结束时一并移除。
- **还原也传播**：清空 / 改回 root 的标签时，Windows 同样把变化传播给后代——会话期间在 root 里新建的文件不会带着 Low 标签留下来（单测断言了这一点）。
- **可见性**：审批预览与结果首行的名字从 `job-object` 改为 `job-object+low-integrity`；状态行仍为 `shell:sandbox`。
- Linux（Landlock）、macOS（拒绝）与未开 `--sandbox` 的路径**不变**。

## 实测事实

设计前用一次性验证程序在本机做了五轮实测（启动方 `elevated=False`），实现期的测试又补了几条：

| 问题 | 结果 |
|---|---|
| 非提权进程能否用自身派生的 Low 令牌起子进程 | 能。仅降完整性、受限令牌 + 降完整性两种变体都成功，无需 `SeAssignPrimaryToken` / `SeIncreaseQuota` |
| 写隔离 | 写 `%USERPROFILE%`、`%TEMP%` → `拒绝访问`（exit 1）；写标为 Low 的 root → 成功 |
| 孙进程 | `cmd` → `python` 写 root 成功；原生 `whoami /groups` 显示 `Low Mandatory Level S-1-16-4096` |
| root 里**原有**的 Medium 文件 | 只标 root 目录，系统自动传播；原有文件可改写、可删除，新文件继承 Low |
| 传播代价 | 10,100 个对象：设 Low ≈ 0.6–0.7 s，还原 ≈ 0.7 s，即 ≈ 0.07 ms / 对象；本仓库 `target/` 约 6,700 个对象 ≈ 0.5 s |
| 无权限改标签的后代 | DACL 只给读的文件保持无标签，**API 仍返回成功**（静默跳过）；该文件对沙箱不可写——多限制方向 |
| 还原 | 设回 Medium 后 Low 进程写 root → `拒绝访问`；会话期间新建的文件随 root 一起失去 Low 标签 |
| 清空标签后的读回 | 描述符是"SACL 存在但为 NULL"（`present=1`、`sacl=NULL`，SDDL `S:AI`），不是 `present=0`——解析必须把这种形态当作"无标签" |
| 完整性 SID | 规范形式是 `S-1-16-<RID>`，**只有 1 个 sub-authority**（`icacls` 写的标签 ACE 长 20 字节）。`AllocateAndInitializeSid(…, 2, 16, RID, …)` 造出的是 `S-1-16-16-RID`，Windows 出于宽容仍按 Low 处理，但不是规范 SID；单测用 `ConvertSidToStringSidW` 锁定 `S-1-16-4096` |
| 工作目录 | 授权 root 来自 `canonicalize`，带 `\\?\` verbatim 前缀。`std::process::Command` 交给 `cmd` 时是普通路径；直接把 verbatim 路径交给 `CreateProcessAsUserW` 时 `cmd.exe` 把它当 UNC 路径，**退回 `C:\Windows` 作为当前目录**。启动器对工作目录与 `%TEMP%` 都先去掉前缀（去掉后仍在 `MAX_PATH` 内时） |
| 重定向失败 | `cmd /C` 遇到重定向失败会中止整行后续命令并以非零退出——退出码本身携带"写被拒"的结论 |
| 开发工具链（TEMP 指进 root 后） | `git` status / log / add / commit ✅；`cargo build --offline` 无依赖与带 13 个缓存依赖均 ✅（rustup 代理、rustc、link.exe 全链路）；Python `tempfile` ✅；PowerShell ✅ |
| 开发工具链（TEMP 默认） | `cargo build` 在 `link.exe` 失败：`LNK1104 无法打开文件 …\Temp\lnk{GUID}.tmp` |
| msys / Cygwin 程序 | **不能运行**：Git Bash 的 `whoami` / `find` 在 `NtCreateDirectoryObject(\BaseNamedObjects\msys-2.0S5-…)` 报 `0xC0000022` |
| 网络 | 不受限（`curl https://example.com` → 200），与 Linux 第一批一致 |

## 为什么不是别的做法

- **AppContainer**：读也受限——用户目录下的工具链（`~/.cargo`、`~/.rustup`、`%LOCALAPPDATA%\Programs`）默认不可读，要逐目录授 ACE 才能用；对本项目的"在 root 里跑构建 / 测试"场景代价大得多。Low 完整性只限写，读保持原样。
- **`icacls` 子进程**：多一个外部工具依赖、每对象一个进程、错误不可区分；直接调 `SetNamedSecurityInfoW` 一次调用 0.7 ms 级（不含系统传播）。
- **每条命令标注 + 还原**：`Sandbox::prepare` 本就每条命令调用一次，但标注 + 还原各 ≈ 0.07 ms × 对象数，每条命令都付一遍太浪费；挂在 `Registry` 上懒加载，每个问题只付一次（`Registry` 按问题构造、源码里没有 `process::exit`，所有退出路径都会析构）。
- **进程级静态守卫**：静态量不析构，等于永不还原。
- **自己递归遍历后代**：Windows 的标签传播已经做了，再遍历一遍只是重复付费。
- **不重定向 TEMP**：那等于宣布 Windows 沙箱下不能编译。
- **`std::process::Command` 启动再降完整性**：完整性是令牌属性，`Command` 不暴露令牌；`CreateProcessAsUserW` 是唯一不新增依赖又能带令牌的路径，而 `std::process::Child` 没有 `FromRawHandle`，所以需要一个自己的 `Process` 类型。

## 实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/sandbox.rs` | Windows：`Label` 守卫（`acquire` 读 → 分类 → 设、`Drop` 清临时目录 + 原样还原）、`read_label` / `parse_label`（严格解析：ACE 类型、长度、sub-authority 数、authority）、`write_label` / `label_sacl`、`integrity_sid`、`low_token`、`HandleList`（属性列表 RAII）、`Sandbox::spawn` → `spawn_with_token` → `create_low_process`（管道、`NUL`、环境块、`CreateProcessAsUserW`）、`Process`（句柄所有者，`id` / `try_wait` / `kill` / `wait`）、`plain`（去 verbatim 前缀）；`NAME = "job-object+low-integrity"`、`TEMP_DIR_NAME`。非 Windows：`Label` 空壳，`temp_dir()` 为 `None` |
| `src/shell.rs` | `Tree` trait（`Child` 与 `sandbox::Process` 共用的 `id` / `try_wait` / `kill` / `wait`）让 `kill_tree` / `stop` / 等待循环对两种启动方式一视同仁；`spawn_std` 是原来的 std 启动；`run_sandboxed` 接收临时目录并把 `TEMP` / `TMP` 传入；Windows 沙箱分支改走 `Sandbox::spawn`；`drain` 接受 `Box<dyn Read + Send>` |
| `src/tools.rs` | `Registry.label: Mutex<Option<Label>>`（`Registry` 以 `&self` 跨线程共享，所以是 `Mutex`）；`execute_shell` 首次使用时 `Label::acquire`，失败映射为 `Cannot enforce shell sandbox`；`readonly_child` 继承 `Default` |
| `src/permissions.rs` | `Registry` 构造处补 `label` 字段 |
| `src/main.rs` | USAGE 的 `--sandbox` 说明加 Low 完整性与限制 |

## 测试与验收

- Rust 单测（Windows，`cargo test --bin rcc -- sandbox shell`）：
  - `label_classification_only_lowers_medium_or_low`：Untrusted / High / System / Protected / 未知拒绝，Low / Medium 放行；
  - `label_roundtrip_restores_what_it_found`：无标签 → Low → 析构后无标签、临时目录移除；预先 `Medium(OI)(CI)` 与 `icacls` 写的 `Medium(NW)` 不可继承形式都原样还原；已是自家标签时不还原；被强杀留下的临时目录被复用并在结束时移除；
  - `label_refuses_other_levels_and_leaves_the_root_alone`：Untrusted 标签拒绝、root 不动、临时目录不创建（Medium 进程不能把标签升到 High，所以用 Untrusted 测拒绝分支）；
  - `integrity_sid_is_the_standard_form`：`S-1-16-4096` / `S-1-16-8192`；
  - `plain_strips_the_verbatim_prefix_cmd_refuses`：`\\?\C:\x` → `C:\x`，UNC 与超长路径保持原样；
  - `env_block_overrides_temp_case_insensitively`：`TEMP` 大小写不敏感地覆盖、隐藏变量跳过、双 NUL 结尾；
  - `low_launch_runs_at_low_integrity_and_confines_writes`：以 canonicalize 后的 verbatim root 启动，`%TEMP%` 落在 root 内、工作目录是 root 本身、root 内与 `%TEMP%` 内写成功、root 外写非零退出且 stderr 非空、文件不存在；会话新建的文件带 Low 标签，守卫析构后 root 与它们都回到无标签、临时目录（含 Low 进程写的文件）被移除；
  - `shell::sandbox_job_object_runs_and_reports` 改用 `tempfile::tempdir()` 子目录并断言新名字。
- Python `tests/shell.py`：
  - `test_sandbox_preview_and_platform_enforcement`：Windows 与 Linux 用同一段脚本——root 内写成功、`../outside.txt` 写入抛 `PermissionError`、文件不存在；名字 `job-object+low-integrity` / `landlock`；
  - `test_sandbox_low_integrity_temp_and_label_restore`（Windows）：`%TEMP%` 是 `<root>\.rcc-sandbox-tmp` 且可写；会话退出后 root 的 SDDL 不再含 `(ML;`、临时目录移除；用 `icacls /setintegritylevel M` 预打标签再跑一次，SDDL 原样恢复；预先放入的残留临时目录被复用并在结束时移除。SDDL 通过 ctypes `GetNamedSecurityInfoW` + `ConvertSecurityDescriptorToStringSecurityDescriptorW` 读取，与区域设置无关（`icacls` 的输出是本地化的）；
  - Job 内存上限、超时杀进程树用例随名字更新。
- 全量 `scripts/verify.py`（fmt / clippy / 全部 Rust 测试 / debug 与 release 构建 / 两轮 Python）、`scripts/coverage.py`；GitHub Actions `ubuntu-latest` / `macos-latest` 不回归。

## 已知边界（仍属 SH-01 后续）

- **msys / Cygwin 程序不能在沙箱里运行**（Git Bash 的 `bash` / `whoami` / `find` / `sed` 等）；原生 Win32 与 MinGW 程序（`cmd`、`python`、`git.exe`、`cargo`、PowerShell）正常。
- **注册表**：HKCU 写入被拒（依赖写 HKCU 的工具会失败）。
- **网络不隔离**；读不隔离。
- **无权限改标签的后代被静默跳过**："root 标了 Low" ≠ "root 下每个文件都可写"；失败方向是多限制。
- **`~/.cargo` 不可写**：需要更新 registry 索引或下载新 crate 的 `cargo build` 会失败；已缓存的 `--offline` 构建正常。
- **传播代价**：首个沙箱命令前 ≈ 0.07 ms × 对象数（含 `target/`、`node_modules`）；问题结束再付一次还原。
- **残留**：rcc 被强杀时标签留在 Low、临时目录留在 root 内，都无害；下次会话直接复用该 Low 标签（不还原），临时目录在下次会话结束时移除。移出 root 的文件保留 Low 标签。还原后 root 留下一个空的 SACL（`S:AI`），与没有标签等价。
- **预先存在的不可继承标签**（如 `icacls /setintegritylevel M`）：root 原样还原；会话期间新建的文件因不继承它而保持无标签——对 Medium 进程无影响。
- **超长路径**：去掉 `\\?\` 后超过 `MAX_PATH` 的 root 保持 verbatim 形式，此时 `cmd.exe` 可能退回 `C:\Windows`——与 std 启动路径的既有行为一致，未额外处理。
- **`%TEMP%` 被重定向**：依赖 `%TEMP%` 位于 root 外的工具（例如与另一个非沙箱进程通过临时文件通信）行为改变。
- **stderr 编码**：`cmd.exe` 自己的消息（如"拒绝访问"）是 OEM 代码页，`shell.rs` 一直按 `from_utf8_lossy` 处理，本批不改（候选：OPEN-ITEMS）。
- hooks 仍走无沙箱执行；仍只支持单条前台命令，不能与文件授权组合。
- Linux 的 `/tmp` 不可写问题（第一批已记录）本批不处理：Landlock 路径的 `TMPDIR` 重定向需要 CI 实测，另立批次（`0.3.30` 已落地，见 [71](71-linux-sandbox-tmpdir.md)；`Label` 自该批起升为平台无关的 `Guard`，本文的 `Label` 指当时的名字）。
