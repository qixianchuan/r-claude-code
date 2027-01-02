# 100 · Shell 可选 stdin（SH-01）

日期：2027-01-02 · 版本：`0.3.59` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SH-01](OPEN-ITEMS.md)。Shell v0（见 [22](22-shell-v0.md)）自 `0.2.1` 起把子进程 stdin 固定为 null，文档一直把它列为「不交互输入」的已知边界；本批给 `Shell` 工具加可选 `stdin` 文本，其它口径不变。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `Shell` 调用只有 `command` 与 `timeout_ms`；`spawn_std` 在没有 stdin 文本时把子进程 stdin 设为 `Stdio::null()` | 模型无法把文本喂给 `sort`、`grep`、解释器脚本等从 stdin 读数据的命令，只能改写成临时文件，或把数据拼进命令行 |
| 2 | 数据拼进命令行会经过 `cmd /D /S /C` 或 `/bin/sh -c` 的引号与转义解析 | 引号、`%`、`^`、`&&` 等字符容易被 shell 解释；数据占用了 4096 字节的命令上限，并在审批预览里与命令混在一起，用户难以区分「要执行的命令」与「要喂入的数据」 |
| 3 | 文档把「stdin 为 null」列为已知边界 | 没有带字节上限、预览、审批记忆键与沙箱口径的声明式入口；Hooks 自 `0.2.11` 起已有 stdin 事件 JSON，Shell 却没有 |

## 二、行为

1. **`Shell` 新增可选 `stdin` 字符串**。省略、`null` 等价于 `0.3.58`（stdin 关闭）；空串允许；最多 16384 字节（`shell::MAX_STDIN_BYTES`）且无 NUL，否则 `tools::parse` 返回 `None`：联网前退出码 3（`ProtocolError: invalid or incomplete model response`），不进入审批。schema 里 `stdin` 为 `string`（描述给出 16384 字节与无 NUL），`required` 仍只有 `command`，`additionalProperties: false`；`SHELL_COMMAND` 描述改为「stdin 关闭，除非提供 `stdin`」。
2. **预览新增一行 `stdin <shown>`**。位置在 `SHELL <root>` / `$ <command>` 之后、`timeout <n> ms` 之前：控制字符按 `edit::visible` 转义，CRLF 显示为 `\n`、孤立 CR 显示为 `\r`，超过 512 字符截断并附原始字节数；该行与 `Subagent` 的 prompt 预览共用 `preview_line`，输出格式不变。
3. **执行路径**。非沙箱下带 `stdin` 的调用走 `shell::run_with_env_input(root, command, timeout, stop, &[], Some(text))`：子进程 stdin 为管道，写线程把 UTF-8 字节一次 `write_all` 后关闭；不带 `stdin` 时仍走 `shell::run`（stdin 为 null），与 `0.3.58` 完全一致。超时/取消、4 MiB 合并输出上限、每流 32 KiB 保留、进程树终止与代码页解码都不受影响；stdin 文本不计入输出上限。
4. **沙箱统一拒绝**。`--sandbox` 下带 `stdin` 的调用在打印任何预览之前返回 `Shell stdin is not supported under the sandbox`（工具结果 `Failed`，没有 `exit_code`），所有平台一致；原因是 Windows 启动器没有 stdin 管道，平台间行为不一致比明确拒绝更糟。`execute_shell` 保留同样的防御检查。
5. **权限、规则、审计、Hook 与审批记忆的口径**。`hook_input`、规则 `target`、连续拒绝计数键与审批标签 `shell:{command}` 仍只看 `command`；`allow-always` 的记忆键是 `wire_args` 的完整 JSON（含 `stdin`），因此「同命令不同 stdin」是另一次调用，需要重新确认，首次 `Always` 之后的同键调用审计仍记 `remembered`。
6. **CLI 与其它工具不变**。`rcc demo`、`rcc apply`、`rcc mcp` 与 Hooks 的 stdin 事件 JSON 均未改动；本批不新增开关。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` | 通过，无格式差异 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过（首跑两处 `cloned_ref_to_slice_refs` 改为 `std::slice::from_ref` 后通过） |
| `cargo test --locked` | 通过：161 单测 + 11 离线集成 = **172**（0.3.58 为 160 + 11 = 171；新增 1 个 tools 单测 `shell_stdin_parse_schema_wire_and_execution`） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 260 tests in 36.099s`、Release `Ran 260 tests in 36.505s`，均 OK（12 个文件） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 11603/12396 = 93.60（门限 85%；0.3.58 为 11479/12271 = 93.53%），coverage 轮 Python `Ran 260 tests in 43.078s` OK |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.59`；`target/release/rcc.exe` 10,872,832 字节（10.37 MiB；0.3.58 为 10,785,792 字节 / 10.29 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses（版本头随 0.3.59 重新生成） |
| 链接检查 | checked 1637 local links/anchors in 212 files; broken: 0（`python check_links.py .`） |
| 定向用例 | `cargo test --locked shell_stdin` 1 项；`python tests/shell.py` 23 项 OK（含新增 `test_stdin_is_piped_to_the_command` 与 `test_stdin_is_refused_under_the_sandbox_before_approval`） |
| Windows `sort` 实测 | 纯 Python `subprocess`（与 rcc 无关）：`cmd /D /S /C sort` 以 LF-only 管道输入 `c\na\nb\n` 输出 `???\r\n`；以 CRLF 输入输出 `a\r\nb\r\nc\r\n`。因此用例使用 CRLF 文本；rcc 原样写入字节、不做换行转换 |
| 修前失败样本 | `0.3.58` 基线 `c046f8f` 分离工作树运行新 e2e：`Ran 1 test in 1.246s`、`FAILED (failures=1)`、`AssertionError: unexpectedly None : b'ProtocolError: invalid or incomplete model response\n'`（`tests/shell.py:122`，基线把 `stdin` 当未知字段、联网前退出码 3）；修后通过 |

## 四、为什么不是别的做法

- **stdin 是数据，不是命令**：把文本拼进命令行会让数据经过 shell 的引号与转义解析，还会占用 4096 字节的命令上限；通过管道喂入则原样到达子进程，命令行保持可审计。
- **上限 16 KiB、无 NUL**：与 Hooks 的 stdin 事件 JSON 上限一致，远小于输出侧的 32 KiB / 4 MiB；超过上限的输入在联网前拒绝，不会先审批再失败。空串允许，等价于「关闭的空管道」而不是 null 设备，命令看到的 EOF 相同。
- **预览独立一行并转义**：用户在六位确认前看到的数据与实际写入的字节一致（控制字符转义、长文本截断并附字节数），而不是埋在命令行里；与 `Subagent` 预览共用同一截断规则。
- **沙箱统一拒绝而不是只放行 Linux**：Windows 启动器（`sandbox.rs`）没有 stdin 管道；若 Linux 放行而 Windows 拒绝，同一规则文件在两个平台语义不同。拒绝发生在打印预览之前，用户不会被要求确认一个注定失败的调用。
- **不落临时文件**：临时文件会与 root 写权限、检查点与只读快照授权纠缠，并留下副作用；管道没有这些问题。
- **不记入审计**：stdin 可能含敏感正文，与「审计不记参数」口径一致；审计 `target` 仍是命令原文。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/lib.rs` | `Shell` 新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub stdin: Option<String>` |
| `src/shell.rs` | 新增 `pub const MAX_STDIN_BYTES: usize = 16 * 1024`；`run_with_env_input` / `run_inner` 复用既有 stdin 写线程，未改动 |
| `src/tools.rs` | `SHELL_COMMAND` 描述更新；新增 `SHELL_STDIN`、`SHELL_SANDBOX_STDIN` 与 `fn preview_line(shown, original)`（`prepare_subagent` 改为复用）；`parse` 校验 stdin 字节数与 NUL；`schemas` 增加 `stdin`；`prepare_shell` 先拒绝沙箱 + stdin，再打印预览（`stdin <shown>` 行）；`execute_shell` 沙箱 + stdin 返回 `Failed`，非沙箱带 stdin 走 `shell::run_with_env_input` |
| `src/tools.rs` 测试 | 新增单测 `shell_stdin_parse_schema_wire_and_execution`；既有 `Shell` 字面量补 `stdin: None` |
| `src/permissions.rs` / `tests/offline.rs` | 既有 `Shell` 字面量补 `stdin: None`，无逻辑改动 |
| `tests/shell.py` | schema 断言补 `stdin`；非法参数表补 NUL 与 16385 字节两例；新增 `test_stdin_is_piped_to_the_command`（`sort` + CRLF 文本 → 预览 `stdin c\na\nb\n`、`exit_code: 0`、输出 `a`/`b`/`c`）与 `test_stdin_is_refused_under_the_sandbox_before_approval`（`--sandbox` + stdin → 无 `Confirm`、无预览、结果 `Shell stdin is not supported under the sandbox`） |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.58` → `0.3.59` |
| `THIRD-PARTY.md` | 由 `python scripts/third_party.py` 重新生成版本头，`--check` 通过 |

## 六、验收条件

- 带 `stdin` 的 `Shell` 调用：预览依次打印 `SHELL <root>`、`$ <command>`、`stdin <shown>`、`timeout <n> ms`，确认后文本原样写入子进程 stdin（`sort` 输出有序行），结果含 `exit_code: 0`；不带 `stdin` 的调用预览与结果与 `0.3.58` 逐字节一致。
- `stdin` 超过 16384 字节或含 NUL 时在联网前退出码 3，不出现 `Confirm`；`"stdin":null` 与省略等价。
- `--sandbox` 下带 `stdin` 的调用不打印预览、不询问确认，工具结果为 `Shell stdin is not supported under the sandbox`。
- `allow-always` 记忆键含 `stdin`：同命令不同 `stdin` 需要重新确认；`hook_input`、规则匹配、审计 `target` 与审批标签仍只看 `command`。
- 全量门禁通过：Rust 161 + 11 + Python 260 = **432**；LLVM 行覆盖 93.60（11603/12396）；Release `rcc 0.3.59`；第三方许可证清单与链接检查通过。

## 七、已知边界

- rcc 原样写入 UTF-8 字节，不做换行或编码转换；Windows 自带 `sort` 对 LF-only 的管道输入输出 `???\r\n`（纯 Python 复现，与 rcc 无关），需要 Windows 行文本结束符的命令应由模型提供 CRLF 或改用其它命令。
- 不流式、不交互：写线程在子进程启动后一次性写入并关闭 stdin；若子进程既不读 stdin 又不退出，写线程会阻塞到子进程退出或超时终止（结果与超时一致），上限 16 KiB 使这类阻塞有界。
- `--sandbox` 下所有平台一律拒绝 `stdin`（Windows 启动器没有 stdin 管道）；Linux Landlock 路径技术上可以放行，本批刻意不做，以免平台间语义不同。
- 预览里的 `stdin <shown>` 是转义后的单行（CRLF → `\n`、孤立 CR → `\r`、控制字符转义、超过 512 字符截断并附原始字节数），不是原文逐字回显；审计不记 stdin。
- stdin 文本不计入 4 MiB 合并输出上限，也不受每流 32 KiB 保留规则影响；输出侧的代码页解码、截断计数与失败文案不变。
- Linux/macOS 未在本机重新构建，结论限定为 Windows 11 x86_64 MSVC 本地实测；全部测试使用离线脚本与回环合成服务，未调用真实模型。
