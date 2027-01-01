# 73 · Shell 沙箱第三批复核（Linux 沙箱的临时目录）

日期：2027-01-01 · 版本：`0.3.30` · 基线：`676d4a2`（`0.3.29`） · 平台：Linux（本机 Docker Desktop / WSL2 容器 + GitHub Actions）+ Windows x86_64 MSVC（回归）

对应需求：[71 · Shell 沙箱第三批](../71-linux-sandbox-tmpdir.md)、[OPEN-ITEMS · SH-01](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：`src/sandbox.rs` 的 `Label` 改为平台无关的 `Guard`（临时目录提到外层，Windows 的 `platform::Label` 只剩标签）；`src/shell.rs` 的 `run_sandboxed` 加 `TMPDIR`；`src/tools.rs` / `src/permissions.rs` 的 `Registry.label` 改名 `guard`；`src/main.rs` USAGE 一句；`tests/shell.py` 平台测试加临时目录断言。Landlock 规则、macOS 拒绝、未开 `--sandbox` 的路径不动；无新增依赖。版本 `0.3.30`。
- **背景**：第一批的 Landlock 把写入限制在 root 内，`/tmp` 因此不可写（[69](../69-shell-sandbox.md) 记为边界）；Windows 第二批用 `TEMP` / `TMP` 重定向解决同类问题，并已把"每问题一个临时目录、结束移除、残留复用"的生命周期跑通。
- **风险 1：Linux 侧没有本机验证条件**。决策：用 Docker Desktop（WSL2 内核 5.15，Landlock 可用）起 Debian 容器装同版本 rustc，先跑既有 Linux 单测建立基线，再做"无 `TMPDIR` 时什么会失败"的实测；GitHub Actions 两平台做最终验证。
- **风险 2：重定向改变工具行为**。决策：只重定向三个标准变量（`TEMP` / `TMP` / `TMPDIR`），不改 `PATH`、`HOME`；与 Windows 第二批同一条边界写进文档。
- **风险 3：符号链接 / 残留被利用**。决策：目录由 rcc 在 `Guard::acquire` 时创建或复用；沙箱命令即便把 `.rcc-sandbox-tmp` 换成指向别处的符号链接，写入仍被 Landlock 拒绝（目标在 root 外），不会成为逃逸路径；残留只在被强杀后出现，内容是 rcc 自己的临时文件。
- **风险 4：守卫改名波及 Windows**。决策：Windows 上顺序不变（先降标签再建目录，析构先删目录再还原标签），`Guard` 字段顺序写明并有注释；Windows 的沙箱单测与端到端全部重跑；跨目标 clippy 先行。
- **风险 5：`dead_code` 再次打掉跨平台构建**。`Guard.label` 只为 `Drop` 持有，新版 rustc 对"从不读取的字段"报 `dead_code`，本机 `-D warnings` 已复现；显式 `#[allow(dead_code)]` 加注释，Linux / macOS 目标 clippy 验证。
- **风险 6：Python 断言依赖路径字符串**。决策：脚本内用 `Path.cwd().resolve()` 与 `tempfile.gettempdir()` 解析后比较，不依赖 rcc 规范化后的 root 字面形式。
- **风险 7：命名占用**。决策：`<root>/.rcc-sandbox-tmp` 若是普通文件则拒绝并 fail-closed，不删用户的文件（单测覆盖）。

## 改后复核

- **流程偏差**：改前评审的书面稿落在实现开始之后（容器搭建期间先动了代码），范围与决策与实现一致，但顺序不符合"先设计后实现"的纪律，记一笔。
- **风险 1 复核**：Linux 容器（Debian bookworm、rustc 1.101.0、gcc 12.2、`--security-opt seccomp=unconfined`）里 `sandbox_landlock_blocks_writes_outside_root` 与 `guard_lends_a_temp_dir_inside_the_root_and_removes_it` 通过——`mktemp` 被拒、`$TMPDIR/t.txt` 写成功、root 外写仍被拒、`Guard` 创建 / 复用 / 移除 / 拒绝占用。原计划的"逐工具实测"（python / cc / cargo / git）没做：容器按用户要求提前关闭，[71](../71-linux-sandbox-tmpdir.md) 的实测事实表明确标为未实测，文档里对工具的陈述只到"按各自文档认 `TMPDIR`"。同一轮里两条与本批无关的计时测试（`timeout_stops_blocking_command` / `cancel_stops_blocking_command`）在容器里失败而 CI 上一直是绿的，判断为容器进程组环境差异，未改测试。
- **风险 2 复核**：`run_sandboxed` 只多设 `TMPDIR`（与 `TEMP` / `TMP` 同值），`PATH` / `HOME` 不动；边界写进 [71](../71-linux-sandbox-tmpdir.md)。
- **风险 3 复核**：代码未做额外的符号链接检测，依赖 Landlock 的"目标在 root 外即拒绝"；`Guard::acquire` 只在 `create_dir` 返回 `AlreadyExists` 时接受既存目录，且必须是目录。
- **风险 4 复核**：Windows 17 项沙箱 / Shell / Guard 单测与 4 项端到端通过；`Guard` 字段顺序 `temp` 在前、`label` 在后，`Drop` 先 `remove_dir_all(temp)`，再由字段析构还原标签；`low_launch…` 改用保存的路径断言目录移除，`label_roundtrip…` 的临时目录断言移到 `Guard` 测试。
- **风险 5 复核**：`Guard.label` 的 `dead_code` 在 Windows 本机 clippy 复现并以 `#[allow(dead_code)]` + 注释处理；Windows / `x86_64-unknown-linux-gnu` / `aarch64-apple-darwin` 三目标 `clippy --all-targets -- -D warnings` 干净。
- **风险 6 复核**：脚本以 `Path.cwd().resolve()` 与 `tempfile.gettempdir()` 解析后比较；Windows 端到端通过，Linux 由 CI 验证。
- **风险 7 复核**：`Guard` 单测覆盖"名字被普通文件占住 → `Err(Failed)`，文件原样保留"。
- **门禁**：`verify.py` 通过——Rust **118** 单测（+1）+ **11** 离线集成，Python **225**（数量不变），合计 **354**，Debug / Release 各跑一轮 `OK`；`coverage.py` 通过，LLVM 行覆盖 **9212/9959 = 92.50%**（`sandbox.rs` 92.86%、`shell.rs` 94.95%、`tools.rs` 93.76%、`permissions.rs` 96.57%）；Release `rcc.exe` **10,752,000 字节（10.26 MB）**，`rcc --version` = `rcc 0.3.30`。GitHub Actions run `53061354542`（head `af66419`）两平台通过：Ubuntu Rust 111 单测 + 11 离线集成、Python `Ran 225 tests` 各两轮 `OK (skipped=3)`、LLVM 行覆盖 **8663/9378 = 92.38%**；macOS Python 各两轮 `OK (skipped=4)`。真实模型未重跑：本批不改协议与提示词。

## 实现期修出的问题

1. **`Guard.label` 触发 `dead_code`**：新版 rustc 对只为 `Drop` 持有、从不读取的字段也报错；显式标注并说明意图。
2. **Windows 模块的 `TEMP_DIR_NAME` 导入在非测试构建下未使用**：测试断言移走后该常量只剩测试在用；改为在 `low_launch…` 里保存 `temp_dir()` 的路径再断言，模块导入去掉它。
3. **Heredoc 吞掉反斜杠转义**：用 `bash <<'EOF'` 传给 Python 的补丁里 `\\n` 变成了真实换行，模式匹配落空；改为把补丁脚本写成文件再执行（记忆里已有同一条经验）。

## 非阻塞观察

1. **"没有 `TMPDIR` 时哪些工具失败到什么程度"仍未实测**：本批只证明了 `mktemp` 被拒与 `$TMPDIR` 可写。若后续要为 Linux 沙箱写"能跑哪些构建"的说明，需要在 Linux 上补这一组实测。
2. **容器里的两条计时测试失败**：`sleep 20` 的进程组在 Docker / WSL2 里没有在 4 s 内被杀干净。与本批无关、CI 绿，但如果以后用容器做 Linux 验证，要先把这两条排除或查清原因。
3. **不支持平台上 `Guard::acquire` 也会建目录**：今天走不到（`Registry` 构造时已拒绝 `--sandbox`），只是提醒这个函数本身没有平台判断。
4. **Release 体积小了约 78 KB**（10,829,824 → 10,752,000）：Windows 模块去掉临时目录逻辑后的变化，没有进一步归因。
5. **Docker Desktop 的副作用**：本机启动它会按重启策略自动拉起用户的 `coze-*` 容器；验证容器已删除、Docker Desktop 已关闭。这条只记在记忆里，不进仓库文档。

## 结论

通过。Linux 的 `--sandbox` 命令现在和 Windows 一样有一个 root 内的可写临时目录（`TMPDIR` / `TMP` / `TEMP` 指向 `<root>/.rcc-sandbox-tmp`），随问题创建和移除；Landlock 规则与既有隔离不变；守卫升为平台无关后 Windows 行为不变。354 项测试与 92.50% 行覆盖通过门禁，三目标 clippy 干净；Linux 的运行时验证来自本机容器实测与 GitHub Actions。剩余边界（网络 / 读隔离 / seccomp / macOS / 后台流式 / 逐工具实测）仍归 SH-01，见 [OPEN-ITEMS](../OPEN-ITEMS.md)。
