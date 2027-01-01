# 72 · Windows Shell 输出的代码页解码（SH-01）

日期：2027-01-01 · 版本：`0.3.31` · 平台：Windows x86_64 MSVC（本地实测）

> `0.3.37` 修订：本文保留 `0.3.31` 当时的结论。回退候选、截断流的处理与"已知边界"第二条已由 [77 · 代码页回退策略定稿](77-code-page-fallback-policy.md) 更正，当前行为以该文为准。

[70 · 低完整性写隔离](70-low-integrity-sandbox.md)末尾留了一条候选：`cmd.exe` 自己的消息（如"拒绝访问"）是 OEM 代码页，而 `shell.rs` 一直按 `from_utf8_lossy` 处理。本批把这个候选收掉：`Output::format` 不再只认 UTF-8，非 UTF-8 的输出按代码页严格解码。不改启动方式、不加依赖。

## 行为

- **先试 UTF-8**：字节本身是合法 UTF-8 时原样使用——rcc 自己的输出、`git`、`rustc`、Node 等现代工具走这条快路径，行为与之前完全一致。
- **再按代码页回退**：不是合法 UTF-8 时，依次用 `GetConsoleOutputCP`（控制台输出代码页，即 `cmd.exe` 与原生程序实际写出的那个）、`GetOEMCP`、`GetACP` 做**严格**解码（`MultiByteToWideChar` 带 `MB_ERR_INVALID_CHARS`，不允许替换字符），取第一个"每个字节都映射成功"的代码页。
- **都失败才 lossy**：三个代码页都映射不了才退回 `from_utf8_lossy`；空输入直接返回空串。
- 解码只作用于展示层（`Output::format` 的 `stdout` / `stderr` 两段）；`Output` 里的原始字节、退出码、截断计数 `stdout_total` / `stderr_total` 不变。
- 非 Windows 平台仍是 `from_utf8_lossy`（Unix 管道的编码不由 rcc 决定，本批不改）。
- USAGE 的 Shell 段落补一句说明。

## 实测事实

本机（中文 Windows，`GetOEMCP` = `GetACP` = 936，控制台输出代码页 = 65001）：

| 问题 | 结果 |
|---|---|
| Python 经管道写出 GBK 字节（`sys.stdout.buffer.write('拒绝访问'.encode('gbk'))`） | 修复前 `from_utf8_lossy` 只能给出替换字符；修复后按 65001 严格解码失败 → 936 成功，结果 `拒绝访问`，无 `U+FFFD`（Python 端到端用例 `test_console_code_page_output_is_decoded` 断言这两点） |
| GBK 字节 `BE DC BE F8 B7 C3 CE CA` 用 65001 严格解码 | 失败（`None`），转到下一个代码页 |
| 同一组字节用 936 严格解码 | `拒绝访问` |
| 合法 UTF-8 的输出 | 走快路径，逐字节不变（`decode_keeps_utf8_output`） |
| 空输出 | 空串，不加替换字符 |
| 三个代码页全失败 | lossy，输出含 `U+FFFD`（单测断言"含替换字符"而不是整串相等，避免绑死 UTF-8 的替换粒度） |

**未实测**：真实"控制台代码页 936 + 程序写 GBK"的完整对话。本机控制台代码页是 65001，只能验证"回退链最终落到 OEM/ANSI 936"这条路径；控制台代码页本身为 936 时的首选项分支，只有显式传入 936 的单测覆盖。

## 为什么不是别的做法

- **只按 `GetOEMCP` 解码**：控制台代码页是 `cmd.exe` 与多数原生程序真正的写出编码（用户 `chcp 65001` 后它们跟着变），OEM 只是系统默认值，会落后于实际。
- **只按 `GetACP` 解码**：`GetACP` 是 ANSI 代码页，服务的是窗口消息与 `-A` API 的默认值，不是控制台输出。
- **按字节猜（例如先试 GBK 再试 UTF-8）**：中文/日文区间有大量"两种都合法"的字节序列，猜错就是静默乱码；先 UTF-8 严格判定只会在字节确实不是 UTF-8 时回退。
- **用宽松解码（不带 `MB_ERR_INVALID_CHARS`）**：Windows 会把无法映射的字节替换成 `?`，等于换个理由丢信息，而且无法据此判断"这个代码页不适合"。
- **在子进程上设 `chcp` / 改 `PYTHONIOENCODING` 等环境变量**：改的是被观察对象的行为，用户命令的语义跟着变；解码属于展示层的事。
- **把原始字节交给模型**：工具结果本来就是文本，非 UTF-8 字节进不去 JSON 字符串。

## 实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/shell.rs` | `decode`（Windows 上是"UTF-8 → 代码页回退"，其它平台 `from_utf8_lossy`）、`decode_first`（按给定代码页顺序取第一个严格成功者）、`code_pages`（`GetConsoleOutputCP` / `GetOEMCP` / `GetACP` 去重去零）、`decode_with`（单代码页严格解码，失败返回 `None`）、`kernel32` 的三个 FFI 声明；`Output::format` 两处改调 `decode` |
| `src/main.rs` | USAGE 的 Shell 段落补一句解码规则 |
| `tests/shell.py` | 新增 `test_console_code_page_output_is_decoded`（Windows 且 OEM 代码页 936 时执行，其余平台/语言环境跳过） |

## 测试与验收

- Rust 单测 **120**（+2：`decode_keeps_utf8_output`、`decode_falls_back_through_code_pages`），离线集成 **11**（数量不变）。
- Python **226**（+1）：`test_console_code_page_output_is_decoded` 走完整"模型 → Shell 审批 → 结果"链路，断言结果含 `拒绝访问` 且不含 `U+FFFD`。
- 每轮门禁：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 全绿。覆盖率与端到端见批次复核 [75](review/75-windows-output-codepage.md)。

## 已知边界（仍属 SH-01 后续）

- **子进程自己改了代码页**（`cmd /c "chcp 936 & ..."`）：rcc 只能用自己进程能读到的代码页，子进程内部切换后的字节仍可能解错。
- **代码页无法表示目标字符时只能 lossy**：例如控制台 437 环境下程序写 GBK，两者都对不上就只能给替换字符。（`0.3.37` 更正：实际并非如此。单字节代码页能映射每一个字节，这里得到的是没有提示的乱码而不是替换字符；见 [77](77-code-page-fallback-policy.md)。）
- **同一流里混用多种编码**：按整段字节判断，不逐段猜；混排输出仍会出现替换字符。
- **Unix 未改**：`/bin/sh` 管道的编码由程序与 locale 决定，仍按 `from_utf8_lossy` 处理。
- 沙箱、超时、审批、截断计数与 `32 KiB` 每流上限都不变。
