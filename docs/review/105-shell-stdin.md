# 105 · Shell 可选 stdin 复核

日期：2027-01-02 · 版本：`0.3.59` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SH-01](../OPEN-ITEMS.md) · 设计稿：[100 · Shell 可选 stdin](../100-shell-stdin.md)

## 一、范围

- 目标：给 `Shell` 工具加可选 `stdin` 文本（≤16384 字节、无 NUL），经管道原样写入子进程；预览新增 `stdin <shown>` 行；`--sandbox` 下统一拒绝；权限、规则、审计、Hook、连续拒绝计数与输出上限口径不变。
- 基线：`master` `c046f8f`（`0.3.58`）；开发分支 `feat/0.3.59`。
- 生产改动：`src/lib.rs`（`Shell.stdin`）、`src/shell.rs`（`MAX_STDIN_BYTES`）、`src/tools.rs`（常量、`preview_line`、`parse`、`schemas`、`prepare_shell`、`execute_shell`；`prepare_subagent` 复用 `preview_line`）。
- 测试改动：`src/tools.rs` 新增 1 个单测 `shell_stdin_parse_schema_wire_and_execution`，既有 `Shell` 字面量补 `stdin: None`（`src/permissions.rs`、`tests/offline.rs` 同）；`tests/shell.py` 新增 2 个端到端用例并补 schema/非法参数断言。
- 文档改动：新增 `docs/100-shell-stdin.md` 与本复核；同步 `docs/22`、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md`。
- 本批规模：Rust 单测 160 → **161**（+1）+ 离线集成 11，Python 258 → **260**（+1 个文件内 2 例，12 个文件），合计 429 → **432**。

## 二、修前失败样本

在 `0.3.59` 代码合入前，用 `0.3.58` 基线 `c046f8f` 创建干净的分离工作树与独立 `CARGO_TARGET_DIR` 构建 debug `rcc`，在主工作树以该二进制运行新增 e2e `Shell.test_stdin_is_piped_to_the_command`：

- 修前 0.3.58 基线 `c046f8f`：`Ran 1 test in 1.246s`、`FAILED (failures=1)`、`AssertionError: unexpectedly None : b'ProtocolError: invalid or incomplete model response\n'`（`tests/shell.py:122`）。基线的 `Shell` 带 `deny_unknown_fields`，把 `stdin` 当未知字段 → `tools::parse` 失败 → 联网前退出码 3，审批从未出现。
- 修后 0.3.59：预览 `stdin c\na\nb\n`，`sort` 输出 `a`/`b`/`c`，`exit_code: 0`；`tests/shell.py` 23 项 OK。

## 三、风险与决策

1. **把数据当命令执行的注入面**：stdin 文本不经过 shell 解析，反而缩小了注入面——此前模型只能把数据拼进命令行，经过 `cmd /D /S /C` 的引号与 `%`/`^` 解释。预览把命令与数据分行显示，用户确认的是两段独立内容。
2. **审批记忆被放宽**：`allow-always` 记忆键是 `wire_args` 的完整 JSON，含 `stdin`；单测钉死同命令不同 `stdin` 不被记忆（`remembered(&bare) == false`），不同 `stdin` 需要重新六位确认。
3. **沙箱下的平台分裂**：Windows 启动器没有 stdin 管道，Linux 的 `spawn_std` 技术上可以放行。决策是所有平台统一拒绝，并放在打印预览之前（用户不会被要求确认一个注定失败的调用）；e2e 断言 `--sandbox` + stdin 时无 `Confirm`、无 `$ echo hi` 预览、结果为固定文案。
4. **无界写入阻塞**：写线程对管道 `write_all`，子进程不读 stdin 时会阻塞到它退出；超时仍由主循环的 deadline 终止进程树，写线程随后返回。上限 16 KiB 保证阻塞有界，且与 Hooks 的 stdin 事件 JSON 上限一致。
5. **输出上限与截断被绕过**：stdin 文本不计入 4 MiB 合并输出上限，也不受每流 32 KiB 保留影响；`run_inner` 未改动，既有 32 KiB / 4 MiB 单测与 e2e 无需修改即通过。
6. **Windows `sort` 的 LF 怪癖**：首版用例以 LF 文本喂 `sort` 得到 `???\r\n`，用纯 Python `subprocess` 复现确认与 rcc 无关；用例改用 CRLF（Linux `sort` 把 `\r` 当行尾内容，排序结果相同），文档记为实测事实而不是 rcc 的缺陷。
7. **对其它路径的回归**：不带 `stdin` 的调用仍走 `shell::run`（stdin 为 null）；`hook_input`、规则 `target`、连续拒绝计数键与审批标签只看 `command`；`prepare_subagent` 改用共用的 `preview_line`，输出逐字节不变；`rcc demo` / `rcc apply` / `rcc mcp` 与 Hooks 未改动。

## 四、实现期修正

- **替换计数断言**：`Cargo.toml` 只有 1 处 `version = "0.3.58"`，按 3 处断言的替换在写入前中止，改为 1 处后成功。
- **`tests/shell.py` 非法参数表缩进不匹配**：按读到的两行做精确替换失败（无写入），改为以单行 `dict(command='x\0y')]:` 为锚插入两例。
- **预览转义首版**：`replace(['\n', '\r'], "\\n")` 把 CRLF 显示成 `\n\n`；改为 CRLF → `\n`、剩余 `\n` → `\n`、孤立 `\r` → `\r`。
- **`tests/offline.rs` 漏改**：`cargo test --no-run` 报 `E0063: missing field stdin`（`tests/offline.rs:205`），补 `stdin: None` 后通过；该文件是 LF 行尾。
- **Windows `sort` LF 输出 `???`**：见三.6，用例改 CRLF。
- **clippy `cloned_ref_to_slice_refs`**：首跑门禁 `CLIPPY=101`（`&[stdin.clone()]` ×2）导致 `VERIFY=1`（`verify.py` 先跑 clippy），改为 `std::slice::from_ref(&stdin)` 后重跑全部门禁。
- **生成文件与清理**：红灯用分离工作树与独立目标目录已删除（非强制 `git worktree remove`），无残留；主工作树未混入基线构建产物。

## 五、结果

| 检查 | 结果 |
|---|---|
| `cargo fmt --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：161 单测 + 11 离线集成 = **172**（0.3.58 为 160 + 11 = 171；新增 1 个 tools 单测 `shell_stdin_parse_schema_wire_and_execution`） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 260 tests in 36.099s`、Release `Ran 260 tests in 36.505s`，均 OK（12 个文件） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 11603/12396 = 93.60（门限 85%；0.3.58 为 11479/12271 = 93.53%），coverage 轮 Python `Ran 260 tests in 43.078s` OK |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.59`；`target/release/rcc.exe` 10,872,832 字节（10.37 MiB；0.3.58 为 10,785,792 字节 / 10.29 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses |
| 链接检查 | checked 1637 local links/anchors in 212 files; broken: 0（`python check_links.py .`） |
| 修前失败样本 | `0.3.58` 基线 `c046f8f` 分离工作树运行新 e2e：`Ran 1 test in 1.246s`、`FAILED (failures=1)`、`AssertionError: unexpectedly None : b'ProtocolError: invalid or incomplete model response\n'`（`tests/shell.py:122`，基线把 `stdin` 当未知字段、联网前退出码 3）；修后通过 |
| 定向用例 | `cargo test --locked shell_stdin` 1 项；`python tests/shell.py` 23 项 OK |
| 本批测试账 | Rust 161 + 11 + Python 260 = **432**（0.3.58 为 429） |

## 六、未实测与边界

- stdin 原样写入 UTF-8 字节，不做换行/编码转换；Windows `sort` 对 LF-only 输入输出 `???\r\n`（纯 Python 复现），用例使用 CRLF。
- `--sandbox` 下所有平台一律拒绝 `stdin`；写线程一次性写入后关闭，不流式、不交互，子进程不读 stdin 时写线程阻塞到其退出或超时。
- 审计与 `--trace-tools` 不记 stdin；预览为转义后的单行；stdin 文本不计入 4 MiB 输出上限。
- 未用真实模型验证；全部端到端使用回环合成模型服务，符合本仓库离线验收口径。Linux/macOS 未在本地复跑，仅依赖跨平台 Rust 代码与 CI 配置；本批结论限定为 Windows 11 x86_64 MSVC 本地实测。
