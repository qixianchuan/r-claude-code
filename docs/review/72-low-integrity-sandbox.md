# 72 · Shell 沙箱第二批复核（Windows 低完整性写隔离）

日期：2026-12-31 · 版本：`0.3.29` · 基线：`52cfc62`（`0.3.28`） · 平台：Windows x86_64 MSVC

对应需求：[70 · Shell 沙箱第二批](../70-low-integrity-sandbox.md)、[OPEN-ITEMS · SH-01](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：`src/sandbox.rs` Windows 段新增 `Label` 守卫与 `Sandbox::spawn`；`src/shell.rs` 的 Windows 沙箱分支改走自定义启动并重定向 `TEMP` / `TMP`；`src/tools.rs` 的 `Registry` 懒加载 `Label`、`execute_shell` 改 `&mut self`；`src/main.rs` USAGE 一句。Linux Landlock、macOS 拒绝、未开 `--sandbox` 的路径不动；无新增依赖。版本 `0.3.29`。
- **背景**：第一批的 Job Object 不限文件写入。设计前用一次性验证程序做了五轮实测（结论见 [70](../70-low-integrity-sandbox.md) 的实测事实表），本评审的风险都对应其中某条实测。
- **风险 1：用 `CreateProcessAsUserW` 替代 `Command::spawn`，破坏标准句柄语义或泄漏句柄**。决策：`STARTUPINFOEX` + `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 只继承 stdin / stdout / stderr 三个句柄（与 Rust 标准库的做法一致），否则 `bInheritHandles=TRUE` 会把 rcc 自己的会话日志句柄等一并交给低完整性子进程；stdin 为 `NUL`，stdout / stderr 为管道，读端在父进程取消可继承。Python 端到端覆盖输出、超时杀进程树、Job 内存上限。
- **风险 2：改动用户目录的安全标签**。决策：只动授权 root；先读后改，原 ACE 原样记录并在 `Registry` 析构时原样还原；High / System / Protected / 未知一律拒绝；残留 Low 无害且一条 `icacls` 可修；文档与 USAGE 明示。传播遇到无权限的后代会静默跳过（实测），失败方向是多限制，不探测、只记录。
- **风险 3：传播代价随对象数线性增长**。决策：挂在 `Registry` 上懒加载，每个问题只付一次而不是每条命令一次；本仓库规模 ≈ 0.5 s；已是 `Low(NW)(OI)(CI)` 时跳过重设。
- **风险 4：工具链在 Low 下不可用**。实测 `link.exe` 写 `%LOCALAPPDATA%\Temp` 失败、msys 程序无法启动。决策：子进程 `TEMP` / `TMP` 指进 root（这是让编译能跑的必要条件，不是优化）；msys 限制写进文档与 USAGE，不做探测。
- **风险 5：测试误伤真实目录**。第一批的单测用 `std::env::temp_dir()` 当 root；若照旧，就会把用户整个临时目录标成 Low 再还原。决策：所有沙箱测试改用 `tempfile::tempdir()` 的子目录。
- **风险 6：跨平台回归**。`Label` 在非 Windows 是无字段空壳，`run_sandboxed` 签名变化对 Linux 只是多传一个 `None`；GitHub Actions 两平台跑 `verify.py` 验证。
- **风险 7：依赖未文档化 API**。第一批已用 `NtResumeProcess`；本批新增的全是文档化 Win32（令牌、`CreateProcessAsUserW`、`SetNamedSecurityInfoW`、管道、属性列表），零新 crate。
- **风险 8：还原时机**。`Registry` 按问题构造与析构，源码里没有 `process::exit`，所以 RAII 覆盖全部正常退出路径；只有强杀会残留，已在风险 2 处理。

## 改后复核

- **与改前评审的偏差**：① `execute_shell` 没有改成 `&mut self`——`Registry` 以 `&self` 跨 scoped 线程共享，懒加载改为 `label: Mutex<Option<Label>>`，锁内 `acquire`、锁外执行命令；② `std::process::Child` 没有 `FromRawHandle`，自定义启动需要一个自己的 `Process` 类型，`shell.rs` 为此引入 `Tree` trait（`id` / `try_wait` / `kill` / `wait`），`Child` 与 `Process` 各实现一份，`kill_tree` / `stop` / 等待循环对两种启动方式共用；③ 临时目录不再区分"本次创建 / 复用残留"：`.rcc-sandbox-tmp` 是 rcc 的保留名，`%TEMP%` 总是指过去、`Drop` 总是移除（原设计在复用残留时不重定向，会让 `link.exe` 在被强杀后的下一次会话里再次失败）。
- **风险 1 复核**：属性列表封装为 `HandleList`（RAII，`Drop` 时 `DeleteProcThreadAttributeList`；初始化成功但更新失败时也会 Delete）；`CreateFileW("NUL")`、两对管道、`SetHandleInformation` 取消读端可继承；失败路径逐一关闭。单测 `low_launch_runs_at_low_integrity_and_confines_writes` 与 Python 的输出捕获、超时杀进程树、Job 内存上限用例通过。
- **风险 2 复核**：`Label::acquire` 先读后分类再写，守卫在写标签**之后**、建临时目录**之前**构造，此后任何失败路径都会还原（第一版在临时目录创建失败时直接 `return Err`，root 会停在 Low——实现期自查发现并修正）。`parse_label` 严格：ACE 类型必须是 `SYSTEM_MANDATORY_LABEL_ACE_TYPE`、长度 ≥ 20、sub-authority 数恰为 1、authority 为 16，否则拒绝；清空标签后描述符是"SACL 存在但为 NULL"，按无标签处理。单测覆盖往返、`icacls` 写的不可继承 `Medium(NW)` 形式、Untrusted 拒绝。
- **风险 3 复核**：标签每个问题只降一次（`Mutex` 内懒加载），已是自家标签时不写、不还原；代价数字沿用实测，未再加测。
- **风险 4 复核**：`env_block` 以大小写不敏感方式覆盖 `TEMP` / `TMP`，跳过 `=C:` 这类隐藏变量，双 NUL 结尾（单测）；Python 端到端断言 `%TEMP%` 是 `<root>\.rcc-sandbox-tmp` 且可写；msys 限制写进 USAGE 与 [70](../70-low-integrity-sandbox.md)。
- **风险 5 复核**：所有沙箱单测改用 `tempfile::tempdir()` 子目录；`low_launch…` 用例把 root 再 `canonicalize()` 一次，复现线上 verbatim 路径（见观察 1）。
- **风险 6 复核**：非 Windows 的 `Label` 是无字段空壳、`temp_dir()` 为 `None`、`run_sandboxed` 在 Linux 只多传一个 `None`；Linux 的 `test_sandbox_preview_and_platform_enforcement` 现在与 Windows 共用同一段"root 内写成功 + root 外写被拒"脚本。GitHub Actions 两平台由 CI 验证。
- **风险 7 复核**：新增 FFI 全部是文档化 Win32（`kernel32` 的属性列表 / 管道 / `CreateFileW`，`advapi32` 的令牌 / SID / 命名安全信息 / `CreateProcessAsUserW`），`ConvertSidToStringSidW` 仅测试用；零新 crate，`Cargo.lock` 只有 rcc 自身版本号变化。
- **风险 8 复核**：`run_inner` 每条命令自己持有 `Sandbox`（Job Object），命令结束——含超时 / 取消触发的 `stop`——即释放，kill-on-close 兜底；`Registry` 析构时才析构 `label`（清临时目录、还原标签），此时不会有沙箱进程还在运行。
- **门禁**：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings` 通过；`verify.py` 通过——Rust **117** 单测（+7）+ **11** 离线集成，Python **225**（+1，`shell.py` 14），合计 **353**，Debug / Release 各跑一轮 `OK`；`coverage.py` 通过，LLVM 行覆盖 **9200/9948 = 92.48%**（`sandbox.rs` 92.59%、`shell.rs` 94.95%、`tools.rs` 93.76%、`permissions.rs` 96.57%）；Release `rcc.exe` **10,829,824 字节（10.33 MB）**，`rcc --version` = `rcc 0.3.29`。GitHub Actions：首次 run `53000335777`（`aa857b8`）两平台在 clippy 失败（见实现期问题 6），修复后 run `53003345666`（`7e7a77f`）两平台通过——Rust 110 单测 + 11 离线集成、Python `Ran 225 tests` 各两轮，Ubuntu `OK (skipped=3)`、macOS `OK (skipped=4)`，Ubuntu LLVM 行覆盖 **8627/9341 = 92.36%**。真实模型未重跑：本批只改 Shell 执行路径，协议与提示词不变。

## 实现期修出的问题（测试先行暴露）

1. **verbatim 工作目录让 `cmd.exe` 退回 `C:\Windows`**。授权 root 来自 `canonicalize`，带 `\\?\` 前缀；`std::process::Command` 交给 `cmd` 时是普通路径，而直接把它交给 `CreateProcessAsUserW` 时 `cmd.exe` 视之为 UNC 路径、打印警告并把当前目录改为 `C:\Windows`，Python 端到端全部以 `can't open file 'C:\Windows\sandbox_check.py'` 失败。修复：`plain()` 在去掉前缀后仍不超过 `MAX_PATH` 时返回普通路径，工作目录与 `%TEMP%` 都经它转换；单测 `plain_strips_the_verbatim_prefix_cmd_refuses`，`low_launch…` 改用 canonicalize 后的 root。
2. **完整性 SID 不是规范形式**。`AllocateAndInitializeSid(…, 2, 16, RID, …)` 造出的是 `S-1-16-16-RID`（两个 sub-authority），Windows 出于宽容仍按 Low 处理，所以验证程序与第一版单测都是绿的；但 `icacls` 写的标签 ACE 是 20 字节的 `S-1-16-RID`，严格解析器一上线就拒绝它（Python 端到端第二阶段 `Cannot enforce shell sandbox`）。修复：1 个 sub-authority、RID 在 `base + 8 + 8`，单测 `integrity_sid_is_the_standard_form` 用 `ConvertSidToStringSidW` 锁定 `S-1-16-4096` / `S-1-16-8192`。
3. **`UpdateProcThreadAttribute` FFI 声明多了参数**：真实签名 7 个参数（`lpReturnSize` 是 `PSIZE_T`），第一版按 8 个声明导致参数错位、`CreateProcessAsUserW` 启动失败；同时修正 `InitializeProcThreadAttributeList` / `DeleteProcThreadAttributeList` 所属库（`kernel32`）。
4. **清空标签后读回失败**：描述符是 `present=1`、`sacl=NULL`，第一版把它当错误。
5. **`cmd /C` 的重定向语义**：重定向失败会中止整行后续命令并以非零退出，所以"写 root 外 + 回显 `%errorlevel%`"的断言写法不成立；改为分两次运行（root 内 / root 外），退出码本身携带结论。
6. **跨平台 clippy（CI 首跑失败）**：`Verdict` / `classify` 标的是 `cfg(any(windows, test))`，在 Linux / macOS 的非测试构建里无人引用——私有模块里的 `pub` 项在 bin crate 中同样受 `dead_code` 约束（只有 crate 根的 `pub` 豁免），`-D warnings` 下两平台同时失败，与 `0.3.28` 的 `9e25bef` 同一类问题。修复为 `cfg(windows)`。本地复现与验证的方法：装 `x86_64-unknown-linux-gnu` / `aarch64-apple-darwin` 两个 target 的 std，`cargo clippy --locked --target <t> --all-targets -- -D warnings`（clippy 不链接）；`ring` 的 C 构建脚本需要交叉 C 编译器，用 MinGW `gcc` 顶替（macOS 还要一个过滤 `-arch` / `-mmacosx-version-min` / `-gfull` 的可执行包装），对 `aa857b8` 复现出同样的两条错误、修复后两目标通过。

## 非阻塞观察

1. **`std::process::Command` 对 verbatim 工作目录的处理值得记一笔**：同一路径 std 能让 `cmd` 正常工作，自己调 `CreateProcessAsUserW` 却不行；本批用 `plain()` 对齐，没有进一步追 std 的内部实现。超长路径（去前缀后 > `MAX_PATH`）保持 verbatim，`cmd` 可能退回 `C:\Windows`——与 std 路径行为一致，未额外处理。
2. **stderr 编码**：`cmd.exe` 自己的消息（"拒绝访问"）是 OEM 代码页，`shell.rs` 一直按 `from_utf8_lossy` 处理，工具结果里会出现乱码；本批不改，候选 OPEN-ITEMS（SHELL 编码项）。
3. **`icacls /setintegritylevel` 默认写不可继承标签**：对这类预先存在的标签，root 原样还原，会话期间新建的文件不继承它而保持无标签——对 Medium 进程无影响；已记入 [70](../70-low-integrity-sandbox.md) 已知边界。
4. **残留 Low 标签的语义**：被强杀后 root 停在 Low，下一次会话把它当作"已是自家标签"复用、不还原；因为无法区分是用户设的还是残留，保守选择是不动。无害（Medium 进程照常读写），文档已说明。
5. **还原后 root 留下一个空 SACL**（SDDL `S:AI`）：`SetNamedSecurityInfoW(LABEL_SECURITY_INFORMATION)` 只能写入空 SACL、不能移除 SACL 本身；与无标签等价。
6. **Python 端到端用 ctypes 读 SDDL**（`GetNamedSecurityInfoW` + `ConvertSecurityDescriptorToStringSecurityDescriptorW`，标志 `0x19`）：`icacls` 输出是本地化的，SDDL 与区域设置无关；`LABEL_SECURITY_INFORMATION` 的读取不需要 `SeSecurityPrivilege`。
7. **"Submit Shell alone"**：同一帧的第二个 Shell 调用会被拒绝，所以"每个问题只降一次标签"只能由 Rust 单测与 `Registry` 结构保证，没有 Python 端到端。

## 结论

通过。Windows 的 `--sandbox` 现在同时有 Job Object 资源限制与 Low 完整性写隔离：root 外写入被内核拒绝、root 内与重定向后的 `%TEMP%` 正常工作、标签在会话结束后原样恢复、临时目录随会话移除；Linux / macOS 行为不变。实现期修出的五个问题全部由测试暴露并各有回归用例；353 项测试与 92.48% 行覆盖通过门禁。剩余边界（网络 / 读隔离 / Linux seccomp 与 `/tmp` / macOS / 后台流式）仍归 SH-01，见 [OPEN-ITEMS](../OPEN-ITEMS.md)。
