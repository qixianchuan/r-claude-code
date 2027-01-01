# 71 · Shell 沙箱第三批：Linux 沙箱的临时目录（SH-01）

日期：2027-01-01 · 版本：`0.3.30` · 平台：Linux（本机 Docker Desktop / WSL2 容器实测 + GitHub Actions）+ Windows（回归，本机）

[69 · Shell 沙箱第一批](69-shell-sandbox.md)给 Linux 的 `--sandbox` 命令套上 Landlock，写入只允许发生在授权 root 内——于是 `/tmp` 也不可写，第一批把它记为已知边界。[70 · 低完整性写隔离](70-low-integrity-sandbox.md)在 Windows 上碰到的是同一个问题（Low 完整性写不了 `%LOCALAPPDATA%\Temp`），解法是把 `TEMP` / `TMP` 指进 root。本批把同样的解法补到 Linux：沙箱命令的 `TMPDIR`（连同 `TEMP` / `TMP`）指向 `<root>/.rcc-sandbox-tmp`，每个问题创建一次、结束时移除。不改 Landlock 规则，不加依赖。

## 行为

- **守卫升为平台无关**：`sandbox::Label` 改名 `sandbox::Guard`——"每个问题一份的沙箱状态"。Windows 上它仍先降 root 标签、再建临时目录（顺序不变：目录要继承 Low），析构时先移除目录、再还原标签；Linux 上没有标签这一步，只有临时目录。macOS 等不支持平台在构造 `Registry` 时就拒绝 `--sandbox`，走不到这里。
- **临时目录**：`<root>/.rcc-sandbox-tmp`（与 Windows 同名，rcc 的保留名）。第一次沙箱命令前懒创建（`Registry.guard: Mutex<Option<Guard>>`），问题结束时整个移除；上次会话被强杀留下的残留在下次接管时复用、结束时一并移除；名字被普通文件占着则拒绝（`Cannot enforce shell sandbox`）。
- **环境变量**：`TEMP`、`TMP`、`TMPDIR` 三个都指到该目录。Unix 工具按各自文档认 `TMPDIR`（coreutils `mktemp`、gcc、rustc/cargo 经 `std::env::temp_dir`、Python `tempfile`、git）；Windows 工具认 `TEMP` / `TMP`。
- 其余不变：Landlock 规则集与名字 `landlock`、macOS 拒绝、未开 `--sandbox` 的路径、hooks 无沙箱。

## 实测事实

Linux 侧在本机 Docker Desktop 的 Debian bookworm 容器里实测（WSL2 内核 5.15.167.4、rustc 1.101.0、gcc 12.2、容器以 `--security-opt seccomp=unconfined` 运行），Windows 侧本机回归：

| 问题 | 结果 |
|---|---|
| Landlock 沙箱内 `mktemp`（不重定向） | 被拒（单测断言 `tmp_denied`）——与 root 外任何写入一样 |
| Landlock 沙箱内写 `$TMPDIR/t.txt`（经 `Guard` 重定向） | 成功（单测断言 `guard_tmp_ok`） |
| `Guard` 生命周期（Linux） | 创建 `<root>/.rcc-sandbox-tmp`、复用残留并在结束时移除、名字被普通文件占住则拒绝且不动该文件——单测 `guard_lends_a_temp_dir_inside_the_root_and_removes_it` 通过 |
| 既有 Landlock 写隔离 | 不变：root 内写成功、`../outside.txt` 被拒 |
| 与本批无关的两条计时测试 | `timeout_stops_blocking_command` / `cancel_stops_blocking_command` 在该容器里失败（`sleep 20` 未在 4 s 内结束），GitHub Actions 上一直是绿的；是容器进程组环境的差异，不是回归，记在此以免误判 |
| 具体工具在没有 `TMPDIR` 时的失败程度 | **未实测**：原计划在容器里对 python / cc / cargo / git 逐项实测，容器按用户要求提前关闭；"各类工具认 `TMPDIR`"依据各自文档而非本次实测 |
| Windows 回归 | 守卫改名后 17 项沙箱 / Shell / Guard 单测与 4 项端到端全部通过；标签降 / 还原、临时目录移除、残留复用行为不变 |

## 为什么不是别的做法

- **把 `/tmp` 加进 Landlock 允许规则**：`/tmp` 是全局共享、全员可写的目录，放开就等于放弃隔离——沙箱命令能读改其他进程（包括 rcc 自己）的临时文件，而且跨问题残留。重定向到 root 内则一切都在授权范围内。
- **挂载命名空间私有化 `/tmp`**（`unshare` / `mount --make-private`）：需要 `CAP_SYS_ADMIN` 或设置位辅助程序；Landlock 的价值恰恰是普通用户可用。
- **每条命令一个临时目录**：同一问题里多条命令共享一个目录更接近真实环境，也更便宜；按问题而不是按命令，与 Windows 第二批一致。
- **不重定向**：`/tmp` 不可写意味着常见的编译 / 测试命令在 Linux 沙箱里跑不起来。
- **在 Linux 平台模块里再写一份临时目录逻辑**：两份一样生命周期代码；提到平台无关的 `Guard` 只写一次，Windows 顺带变简单（`platform::Label` 只管标签）。

## 实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/sandbox.rs` | 平台无关的 `Guard { temp, #[cfg(windows)] label }`（`acquire`：Windows 先 `platform::Label::acquire` 再建目录；`temp_dir() -> &Path`；`Drop` 移除目录，字段顺序保证标签最后还原；`label` 字段只为 `Drop` 持有，显式 `#[allow(dead_code)]`）、`TEMP_DIR_NAME` 提到外层；Windows `platform::Label` 去掉临时目录字段，只剩降 / 还原；`plain()` 复用于临时目录路径 |
| `src/shell.rs` | `run_sandboxed` 的环境变量加 `TMPDIR`；Linux 单测改为经 `Guard` 启动，断言 `mktemp` 被拒而 `$TMPDIR` 可写 |
| `src/tools.rs` / `src/permissions.rs` | `Registry.guard`（原 `label`），`execute_shell` 传 `Some(guard.temp_dir())` |
| `src/main.rs` | USAGE 的 Linux 一句补 `TMPDIR` |
| `tests/shell.py` | 平台测试（Windows / Linux 共用脚本）新增：`tempfile.gettempdir()` 解析后等于 `<cwd>/.rcc-sandbox-tmp`、其中可写、会话结束后目录不存在 |

## 测试与验收

- Rust 单测：Windows **118**（+1：`guard_lends_a_temp_dir_inside_the_root_and_removes_it`）；Linux 111（容器实测：`Guard` 测试与改写后的 `sandbox_landlock_blocks_writes_outside_root` 通过）。`label_roundtrip_restores_what_it_found` 去掉临时目录断言（移到 `Guard` 测试），`low_launch_runs_at_low_integrity_and_confines_writes` 改经 `Guard` 启动并断言目录随守卫移除。
- Python **225**（数量不变）：`test_sandbox_preview_and_platform_enforcement` 两平台共用脚本新增 `tmp_in_root=True`、`tmp_writable=ok`、会话后 `.rcc-sandbox-tmp` 不存在；Windows 的 `test_sandbox_low_integrity_temp_and_label_restore` 继续覆盖标签恢复与残留复用。
- 本地 Windows（`0.3.30`）：`verify.py` 通过（Debug / Release 各 `Ran 225 tests ... OK`），Rust **118 + 11**，合计 **354**；`coverage.py` 通过，LLVM 行覆盖 **9212/9959 = 92.50%**（`sandbox.rs` 92.86%、`shell.rs` 94.95%）；Release `rcc.exe` **10,752,000 字节（10.26 MB）**，`rcc --version` = `rcc 0.3.30`；Windows / Linux / macOS 三目标 `clippy -D warnings` 干净。
- Linux / macOS：GitHub Actions run `53061354542`（head `af66419`）两平台通过——Ubuntu Rust 111 单测 + 11 离线集成、Python `Ran 225 tests` 各两轮 `OK (skipped=3)`、LLVM 行覆盖 **8663/9378 = 92.38%**；macOS Python 各两轮 `OK (skipped=4)`。详见 [03](03-acceptance.md) 与 [73 · 复核](review/73-linux-sandbox-tmpdir.md)。

## 已知边界（仍属 SH-01 后续）

- **`TMPDIR` 被重定向**：依赖共享 `/tmp` 与其他进程通信的工具行为改变（与 Windows 的 `%TEMP%` 同一条边界）。
- **会话期间 `git status` 会看到 `.rcc-sandbox-tmp/`**（未忽略时显示为 untracked），问题结束即消失；Windows 第二批同样如此。
- **root 路径不是合法 UTF-8** 时 `run_sandboxed` 拿不到 `&str`，不重定向、照常运行（隔离不受影响，只是工具链会因 `/tmp` 不可写而失败）；Windows 第二批同样如此。
- **残留在下次会话可见**：被强杀会话留下的临时文件，下一次沙箱命令能读到（都是 rcc 自己的临时文件，无害）。
- Landlock ABI ≥ 1 才支持；读隔离、网络限制、seccomp、macOS 沙箱仍缺；hooks 无沙箱；仍只支持单条前台命令，不能与文件授权组合。
