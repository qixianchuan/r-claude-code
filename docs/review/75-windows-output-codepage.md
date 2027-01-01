# 75 · Windows Shell 输出代码页解码复核

日期：2027-01-01 · 版本：`0.3.31` · 基线：`71ce845`（`0.3.30`） · 平台：Windows x86_64 MSVC（本地实测）

对应需求：[72 · Windows Shell 输出的代码页解码](../72-windows-output-codepage.md)、[OPEN-ITEMS · SH-01](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：`src/shell.rs` 的 `Output::format` 改调新的 `decode`，新增 `decode` / `decode_first` / `code_pages` / `decode_with` 与三个 `kernel32` FFI 声明；`src/main.rs` USAGE 补一句；`tests/shell.py` 加一条端到端用例。启动方式、超时、审批、流上限、截断计数均不动；无新增依赖。版本 `0.3.31`。
- **背景**：[70](../70-low-integrity-sandbox.md) 的已知边界里写明 `cmd.exe` 自己的消息是 OEM 代码页、`shell.rs` 一直按 `from_utf8_lossy` 处理，标为候选未落 OPEN-ITEMS。
- **风险 1：解码猜错反而制造乱码**。决策：先做 UTF-8 严格判定（合法就原样用），只在确实不是 UTF-8 时才进代码页回退；每个代码页都用 `MB_ERR_INVALID_CHARS` 严格解码，"能映射每个字节"才采纳，避免宽松解码把不可映射字节换成 `?`。
- **风险 2：回退顺序拍错**。决策：控制台输出代码页优先（`cmd.exe` 与原生程序按它写出，用户 `chcp` 后同步变化），再 OEM、再 ANSI；三者去重去零。
- **风险 3：本机验证不了"控制台代码页 936"这条主分支**。本机控制台代码页是 65001（OEM/ANSI 936），所以决策是：单测直接给代码页参数，覆盖 936 严格解码、65001 严格失败、回退链、全失败 lossy；端到端用例断言"本机这条路径最终还是得到 `拒绝访问` 且没有 `U+FFFD`"，并在非 936 OEM 的环境里跳过。
- **风险 4：改变既有输出断言**。决策：合法 UTF-8 走快路径，所有既有 ASCII / UTF-8 输出逐字节不变；`Output` 的原始字节与 `stdout_total` / `stderr_total` 不动，截断提示行为不变。
- **风险 5：非 Windows 目标被带坏**。决策：`decode` 的非 Windows 分支只保留 `from_utf8_lossy`；新增函数与 FFI 全部 `#[cfg(windows)]`；三目标 clippy 先行验证。
- **风险 6：`unsafe` FFI 签名写错**（[70](../70-low-integrity-sandbox.md) 实现期曾因习惯性写法出错）。决策：只声明三个函数，`MultiByteToWideChar` 用 `*const u8` / `*mut u16` 指针与 `i32` 长度，先查长度再取缓冲区，`needed <= 0` 与 `written <= 0` 都返回 `None`。

## 改后复核

- **风险 1 复核**：`decode` 先 `std::str::from_utf8`，成功即返回；失败才 `decode_first`。`decode_with` 带 `MB_ERR_INVALID_CHARS`（`0x0000_0008`），单测断言同样的 GBK 字节在 65001 下返回 `None`、在 936 下返回 `拒绝访问`。
- **风险 2 复核**：`code_pages()` 依次取 `GetConsoleOutputCP` / `GetOEMCP` / `GetACP`，跳过 0 并去重；单测断言非空。本机实测三者分别是 65001 / 936 / 936，去重后是 `[65001, 936]`。
- **风险 3 复核**：端到端用例 `test_console_code_page_output_is_decoded` 在本机（OEM 936）实际执行并通过——子进程写 GBK 字节，rcc 的结果里出现 `拒绝访问` 且没有 `U+FFFD`；"控制台代码页本身是 936"的分支仍只有显式传参的单测覆盖，已在 [72](../72-windows-output-codepage.md) 的实测事实里标为未实测。
- **风险 4 复核**：`decode_keeps_utf8_output` 断言合法 UTF-8 与空串原样；`drain_keeps_limit_and_still_counts_all`、`captures_stdout_and_exit_code`、`sandbox_job_object_runs_and_reports` 等既有输出断言未改动即通过。
- **风险 5 复核**：新增项全部 `#[cfg(windows)]`（`decode` 本体只多一个 `#[cfg(windows)] if`），非 Windows 构建不受影响；本机 Windows 目标 `clippy --all-targets -- -D warnings` 干净。
- **风险 6 复核**：FFI 一次通过编译与单测，未出现签名修正；实现期无返工。
- **门禁（本轮）**：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过——Rust **120** 单测（+2）+ **11** 离线集成；Python `shell.py` 15 项通过（含新增 1 项）。全量 `verify.py` / `coverage.py` 与覆盖率数字放在本轮批次末尾的集中审查报告里。

## 实现期修出的问题

1. **版本号先改导致 `--locked` 拒绝**：`Cargo.toml` 改成 `0.3.31` 后 `cargo clippy --locked` 直接报 "cannot update the lock file"。按仓库既有做法先 `cargo check --offline` 刷新 `Cargo.lock`，再回到 `--locked`。

## 非阻塞观察

1. **解码只在展示层**：`Output.stdout` / `stderr` 仍是原始字节，若将来要把 Shell 输出落盘或做结构化分析，需要的是"字节 + 代码页"而不是这里解好的字符串。
2. **`code_pages()` 每次调用都查一次**：每条命令两次（stdout / stderr），三个 `Get*CP` 都是无参快调用，未做缓存；如果以后 `format` 变成热点再考虑。
3. **`decode_first` 为空列表时的 lossy 分支**只在单测里触发（`code_pages()` 实际不会为空），属于防御性代码。

## 结论

通过。Windows 上非 UTF-8 的 Shell 输出不再一律变成替换字符：合法 UTF-8 原样保留，其余按控制台输出代码页 → OEM → ANSI 严格解码，都失败才 lossy。Rust 131 项（120 + 11）与 Python `shell.py` 全部通过，启动方式、超时、审批、截断计数与 Unix 路径不变。剩余边界（子进程自行 `chcp`、代码页无法表示字符、同流混编、Unix 未改）记在 [72](../72-windows-output-codepage.md)，SH-01 的沙箱扩展面不变。
