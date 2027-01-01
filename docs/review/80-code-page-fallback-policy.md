# 80 · 代码页回退策略定稿复核

日期：2027-01-01 · 版本：`0.3.37` · 平台：Windows 11 x86_64 MSVC（本地实测，OEM = ANSI = 936，控制台输出代码页 936）

对应需求：[77 · 代码页回退策略定稿](../77-code-page-fallback-policy.md)、[OPEN-ITEMS · SH-01](../OPEN-ITEMS.md)、[78](78-batch-review.md) 的 A4 与 D5。

## 一、范围

`src/shell.rs` 的解码部分（`decode` / `decode_first` / `code_pages` / `candidates` / `is_double_byte` / `guess_of` / `push_stream` / `push_decoded` 与 `Decoded`）、`src/main.rs` USAGE 的一句话、`tests/shell.py` 的三条用例；版本 `0.3.37`。启动方式、超时、审批、流上限、截断计数与 `Output` 的原始字节均不动；无新增依赖。

## 二、修前失败样本（未改动的 `0.3.36` 程序）

| 用例 | 修前结果 |
|---|---|
| `tests/shell.py::test_truncated_utf8_output_stays_utf8` | 整段 `中文输出` 被按 936 解成 `涓\ue15f枃杈撳嚭`，没有任何提示 |
| `tests/shell.py::test_truncated_code_page_output_keeps_its_text` | 整段变成 `ab\ufffd\ufffd`，正文全部丢失 |
| `decode_with(&gbk, 437)` 等单字节代码页（单测固定） | GBK 字节解出 `╛▄╛°╖├╬╩` / `¥▄¥°À├╬╩` / `¾Ü¾ø·ÃÎÊ`，都没有 `U+FFFD` |

## 三、风险与决策

1. **风险：按 [78](78-batch-review.md) 的首选建议"只保留多字节代码页"会伤到西文系统。** 决策前先实测各类程序重定向后写出的编码（见 [77](../77-code-page-fallback-policy.md) 第三节）：`cmd.exe`、PowerShell 与原生工具写的都是控制台输出代码页，而它在西文系统上是单字节的。去掉它，`dir` 列出的带重音文件名会从正确解出退回 `U+FFFD`。因此保留它，去掉排在后面的单字节 OEM / ANSI 候选，并对单字节代码页解出的文本加一行说明。
2. **风险：截断的 UTF-8 被当成别的编码。** 决策：`Utf8Error::error_len()` 为 `None`（只有末尾一个字符不完整）时仍按 UTF-8 处理，不进入代码页回退。只有"末尾不完整"被识别为 UTF-8，流中间夹着非法字节时仍会回退（见边界）。
3. **风险：放宽末尾半个字符会削弱严格性。** 决策：只在"所有候选都无法映射整段"之后去掉**最后一个字节**重试一次；用例 `cut_double_byte_tail_keeps_the_text` 同时断言"中间有非法字节的流仍整段 lossy"。
4. **风险：说明行会改变输出格式。** 决策：说明行只在单字节代码页解码时出现，放在该段正文之后、`[truncated: …]` 之前，独占一行；936 / 932 / 949 / 950 系统与 UTF-8、lossy 路径的输出逐字节不变。

## 四、实现期修正

- 两条新单测与一条端到端用例的期望值最初抄错：代码页 850 对 GBK 字节解出的第 4 个字符是 `°`（U+00B0）而不是 `░`；32768 字节处截断保留的是"中""文"加半个"输"，结尾应为 `中文` + `U+FFFD` 而不是 `中文输` + `U+FFFD`。实现本身无误，只改了期望值。
- 本机基线门禁首次运行时，取消类用例因测试套件自身弹窗并失败（见 [81](81-test-suite-console-window.md)），与本批无关，已单独修掉。

## 五、结果

- `python scripts/verify.py`：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 全部通过；Debug 与 Release 两轮 Python 套件各 `Ran 232 tests ... OK`（其中 1 条来自 [82](82-test-maintainability.md)）。
- Rust **131 单测**（+5：`truncated_utf8_tail_stays_utf8`、`single_byte_code_page_maps_every_byte`、`code_pages_keep_what_cmd_writes_and_double_byte_fallbacks`、`guessed_code_page_is_reported`、`cut_double_byte_tail_keeps_the_text`）+ **11** 离线集成；Python **232**（+2：`test_truncated_utf8_output_stays_utf8`、`test_truncated_code_page_output_keeps_its_text`；`test_console_code_page_output_is_decoded` 改为在所有 Windows 语言环境运行）。
- `python scripts/coverage.py`：LLVM 行覆盖 **9687/10443 = 92.75%**（门禁 85%；`0.3.36` 为 92.69%）。多次运行得到的覆盖行数在 9685 到 9700 之间，偶发相差十几行，没有逐行定位。
- Release `rcc 0.3.37`，**10,833,408 字节（10.33 MiB）**。
- 本机 936 系统上 GBK 输出仍解出 `拒绝访问`，结果中没有说明行。

## 六、未实测与边界

- **非 936 系统上的真实运行未验证**：本机区分不出"没有控制台时 `cmd.exe` 写的是 OEM 还是 ANSI"（两者同为 936），也没有西文或其它双字节系统。单字节代码页的说明行、`console = 0` 的候选表与"UTF-8 控制台下不再按 OEM 猜测"都只有注入代码页的单测覆盖。
- **西文系统上的猜测没有消失，只是不再隐瞒**：Python 按 ANSI 写出的重音字母仍会被按控制台代码页解错，结果里现在有说明行。
- **中间有非法字节的 UTF-8 流仍会进入代码页回退**：只有末尾一个字符不完整被识别为 UTF-8。
- **`code_pages()` 仍每次查询**（[78](78-batch-review.md) 的 A2），本批不动。
