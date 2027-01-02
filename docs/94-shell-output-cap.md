# 94 · Shell 合并输出总量上限（SH-01）

日期：2027-01-02 · 版本：`0.3.53` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SH-01](OPEN-ITEMS.md)。`0.2.1` 起的 Shell v0 只保留每流前 32 KiB，读取排空没有总量上限；本批给一次 Shell/hook 命令的 stdout 与 stderr 加 4 MiB 合并硬上限，超过即终止进程树并返回明确失败。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `0.3.52` 的 `drain` 每个流各自读到 EOF，只保存前 32 KiB，但累计读取字节不设上限 | 持续输出的命令（循环打印、日志洪泛）不会因总量失败，只能等到 10 s 默认或最长 60 s 超时；期间持续占用读取线程、管道与 CPU |
| 2 | 两个流各自有 32 KiB 保留上限，但合并总量无上限 | stdout 与 stderr 分写时仍可产生任意大的合并输出；单流上限限制不了合计 |
| 3 | 只在 `Output::format` 截断或标记而不终止进程 | 命令继续运行到退出或超时；快速退出路径还可能已经写出远超上限的内容 |
| 4 | hook 复用同一 `shell::run_with_env_input` | 故障 hook 的无界输出同样会拖住 hook 链；需要保留既有 32 KiB 截断检查、Pre/Stop fail-closed 与 Post 只告警的语义 |

## 二、行为

1. `src/shell.rs` 新增公开常量 `MAX_TOTAL_OUTPUT_BYTES: u64 = 4 * 1024 * 1024`，表示一次 `run_inner` 调用（一个 Shell 命令或一个 hook 命令）stdout 与 stderr 合计可读取的上限。
2. 每次 `run_inner` 创建一份 `OutputBudget`，stdout 与 stderr 两个 drain 线程通过 `Arc` 共享。每个线程每读到一块（缓冲 8192 字节）就把块大小原子计入合并字节；累计不超过 4 MiB 时继续按每流 32 KiB 保留，累计超过 4 MiB 时置 `exceeded` 并停止读取。
3. 运行循环每 10 ms 轮询：先检查取消旗标，再检查 `budget.exceeded()`；超限时调用 `stop` 终止进程树并返回 `Error::OutputLimit`，然后等待 stdin 写线程与两个 drain 线程结束。
4. 若命令快速写完并退出，轮询可能先看到 `try_wait` 的退出状态；join 两个 drain 线程后再检查一次 `budget.exceeded()`，把 `Ok(status)` 降级为 `Error::OutputLimit`，避免快速退出竞态漏判。
5. 正好 4 MiB 合并输出成功；超过 4 MiB 失败。上限判断是 `after > MAX_TOTAL_OUTPUT_BYTES`：允许等于，超过即置位。成功路径的每流 32 KiB 保留与 `[truncated: shown/total bytes]` 格式不变。
6. `Shell` 工具把 `OutputLimit` 映射为 `Outcome::Failed("Shell output exceeded 4 MiB; process tree terminated")`：不返回 `exit_code` 或已保留片段。hook 把同一错误映射为 `hook output exceeded 4 MiB`；PreToolUse/Stop 继续 fail-closed，PostToolUse 仍只打印一条告警并停止该 tool 后续 hook。hook 既有的 32 KiB stdout 截断检查在 4 MiB 以内照常生效。
7. 错误优先级：循环内取消旗标先于输出预算，取消仍返回 `Cancelled`；输出预算在 `try_wait` 与 deadline 之前检查；已经作为 `Err(Timeout)` / `Err(Cancelled)` 返回的状态不会被 join 后的复检覆盖（复检只降级 `Ok`）。
8. `SHELL` 工具描述、`--allow-shell` 帮助与 hooks 模块文档同步说明 4 MiB 合并上限；不新增参数、环境变量或依赖。
9. 版本升至 `0.3.53`。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` | 全部通过；Rust 152 个单测 + 11 个离线集成（0.3.52 为 149 + 11，新增 2 个 shell 单测与 1 个 hooks 单测） |
| 新增 shell 单测 | `drain_stops_at_the_combined_output_limit`：恰好 `MAX_TOTAL_OUTPUT_BYTES` 成功（保留 32 KiB、total 等于 4 MiB）；`MAX + 1` 时 `exceeded` 为真、total > MAX、保留 ≤ 32 KiB。`drains_share_the_combined_output_limit`：两流各一半恰好成功且合计等于 MAX；一半加一半再多 1 字节时共享置位、合计 MAX + 1、两流保留均 ≤ 32 KiB |
| 新增 hooks 单测 `pre_output_over_total_limit_is_fail_closed` | 预置 `4 MiB + 1` 字节 `flood.txt`，PreToolUse Read hook 执行 `type flood.txt` / `cat flood.txt`，返回精确错误 `hook output exceeded 4 MiB`；既有 32 KiB 截断用例继续通过 |
| 专项 Python shell 套件 | `python tests/shell.py` → `Ran 21 tests ... OK`（0.3.52 为 18 项，新增 3 项） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 253 项，Debug 与 Release 两轮均 `Ran 253 tests ... OK`（37.481s / 36.732s）；Rust 152 单测 + 11 集成 |
| `python scripts/coverage.py` | 门禁通过：`COVERAGE_EXIT=0`，`10835/11612 lines; required 85.0%`（93.31%；0.3.52 为 10713/11489 = 93.25%）；本轮 Python 44.833s |
| Release | `rcc --version` 输出 `rcc 0.3.53`；`target/release/rcc.exe` 10,793,984 字节（10.29 MiB；0.3.52 为 10,799,616 字节 / 10.30 MiB） |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.53`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |
| `python C:/Users/ASUS/Desktop/code/check_links.py .` | `checked 1511 local links/anchors in 200 files; broken: 0` |
| 修前红灯样本（0.3.52 二进制） | 新 e2e `test_combined_output_over_limit_fails_and_kills_tree` 在 3.400s 失败：`AssertionError: 'exceeded 4 MiB' not found in 'Shell timed out after 3000 ms; process tree terminated'`。flood 进程向 stdout 与 stderr 各写 34 × 64 KiB（合计 4,456,448 字节）后睡 30 s；旧代码只按每流 32 KiB 截断并继续读到超时，新代码在超限后终止整棵进程树并返回上限错误 |
| e2e `test_output_at_combined_limit_succeeds` | 两流各写 2 MiB（合并 4 MiB），结果含 `exit_code: 0`，且恰好两条 `[truncated: 32768/2097152 bytes]` 标记 |
| e2e `test_output_over_limit_fails_after_a_quick_exit` | 一次写出 `4 * 1024 * 1024 + 1` 字节 stdout 后立即退出；结果含 `exceeded 4 MiB` 且不含 `exit_code:`（覆盖轮询前退出、join 后复检的路径） |
| e2e `test_combined_output_over_limit_fails_and_kills_tree` | 命令 `timeout_ms=3000`，flood 另起一个睡 30 s 的子进程并记录两个 PID；rcc 退出 0 后两个 PID 均结束，工具结果含 `exceeded 4 MiB` 与 `process tree terminated`，不含 `exit_code:` |

## 四、为什么不是别的做法

- **达到上限即失败并终止进程树，而不是继续读到 EOF 后只截断展示**：0.3.52 已有每流 32 KiB 的保留上限；本批要限制的是持续输出本身的运行成本。若只裁剪展示文本，洪泛命令仍会运行到超时并占用读取线程，模型也收不到完整的错误语义。因此 32 KiB 是展示预算、4 MiB 是运行硬上限，超过后由既有 `stop` 路径结束进程树并返回固定错误。
- **两个 drain 线程共享原子预算，而不是改成主线程统一读管道**：现有结构已是两路独立 drain 线程（防止任一管道写满造成子进程死锁），Windows 沙箱启动路径也复用它们。共享 `Arc<OutputBudget>` 让 stdout+stderr 合并计数的最小改动即可落地，不需要重写管道与平台启动逻辑。
- **主循环与 join 后双处检查，而不是只靠轮询**：快速退出的洪泛命令可能在下一个 10 ms 轮询前结束；只查循环会把它当成功结果。两处检查保证持续输出与瞬时退出都判失败，同时复检不覆盖已经返回的超时/取消错误。
- **固定 4 MiB 常量，不新增配置或环境变量**：SH-01 的目标是让输出有界，而不是提供可调策略；4 MiB 与 `0.3.38` 的 MCP stdio 单次运行 4 MiB stdout 上限同一量级，常量便于测试、错误文案与描述守卫。
- **保留 hooks 的 32 KiB 规则与事件语义**：hook 仍只需要前 32 KiB 的有效输出；超过 4 MiB 时才触发新的硬上限。Pre/Stop fail-closed、Post 只告警的行为不变，避免一次故障 hook 被静默放过。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/shell.rs:16` | `pub const MAX_TOTAL_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;` |
| `src/shell.rs:30` | `Error::OutputLimit`（位于 `Cancelled` 与 `SandboxUnavailable` 之间） |
| `src/shell.rs:262` | `struct OutputBudget { used: AtomicU64, exceeded: AtomicBool }`；`:276` `charge()` 以 `fetch_add` + `saturating_add` 计数并在超过上限时置位；`:289` `exceeded()` |
| `src/shell.rs:294` | `drain` 接收 `&Arc<OutputBudget>`，读块前检查、读块后 `charge`，超限即 `break` 并停止读取 |
| `src/shell.rs:579` | `run_inner` 创建一份 budget 并传给两个 drain；`:597` 轮询检查 `budget.exceeded()` 后 `stop` 并返回 `OutputLimit`；`:622` join 后 `Ok(_) if budget.exceeded() => Err(Error::OutputLimit)` |
| `src/shell.rs:679` | 单测 `drain_stops_at_the_combined_output_limit`；`:706` `drains_share_the_combined_output_limit` |
| `src/tools.rs:89` | `const SHELL` 描述追加每流 32 KiB 与 4 MiB 合并上限及过滤建议 |
| `src/tools.rs:572` | `execute_shell` 将 `Error::OutputLimit` 映射为 `Shell output exceeded {} MiB; process tree terminated`；`:1333` 描述守卫断言 4 MiB 文案 |
| `src/hooks.rs:4` | 模块文档更新为 32 KiB per-stream 与 4 MiB combined cap；`:441` `run_entry` 映射 `hook output exceeded {} MiB`；`:839` 单测 `pre_output_over_total_limit_is_fail_closed` |
| `src/main.rs:468` | `--allow-shell` 帮助增加 `4 MiB combined output cap; exceeding it terminates the process tree` |
| `tests/shell.py:294` | e2e `test_combined_output_over_limit_fails_and_kills_tree`；`:319` `test_output_at_combined_limit_succeeds`；`:333` `test_output_over_limit_fails_after_a_quick_exit` |
| `docs/22-shell-v0.md` | 输出合同与已知边界追加 `0.3.53` 合并上限说明 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.52` → `0.3.53`；`THIRD-PARTY.md` 头行重新生成 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；Rust 单测 152、离线集成 11。
- 合并输出恰好 4 MiB 成功并保留每流 32 KiB 截断标记；超过 4 MiB 失败，错误为 `Shell output exceeded 4 MiB; process tree terminated`，不返回 `exit_code`，进程树被终止。
- 持续输出到上限（flood）与写出后立即退出（quick exit）两条路径都判失败；取消仍返回 `Cancelled`，已返回的超时错误不被复检覆盖。
- hook 合并输出超过 4 MiB 返回 `hook output exceeded 4 MiB`；Pre/Stop fail-closed、Post 只告警与 32 KiB 截断行为不变。
- `python scripts/verify.py` 退出 0：Python 12 个文件 253 项，Debug 与 Release 两轮通过；`python scripts/coverage.py` 通过 85% 门禁，本批 10835/11612 = 93.31%。
- Release `rcc --version` 为 `rcc 0.3.53`；`THIRD-PARTY.md` 头行已同步且 `--check` 通过；链接检查 0 断链。

## 七、已知边界

- 预算粒度是每次 `run_inner` 调用（一条 Shell 命令或一条 hook 命令），不跨命令、跨问题累计；MCP 的 4 MiB stdout 上限（0.3.38）独立，不受本批影响。
- 上限是“已读取字节超过 4 MiB 即失败”的阈值，不是精确到字节的读取停止点：两个线程各以 ≤8 KiB 的块并发计数，置位时另一线程可能已在读取或刚读到下一块，内部计数与触发点可能略高于 4 MiB；保留字节仍严格受每流 32 KiB 限制，错误文案固定为 4 MiB。
- 触发上限返回 `Outcome::Failed`，工具层只返回固定错误，丢弃本次已保留的 stdout/stderr 片段；命令非零退出码也不作为 `exit_code` 返回。hook 的映射与事件语义同上。
- 检测由 10 ms 轮询驱动，进程树终止与管道关闭需要少量时间；极快的外部写入方可能在终止前继续写出若干数据，但 rcc 不再继续读取超出预算的流。
- 取消旗标优先于输出预算；输出预算在 `try_wait` 与 deadline 之前检查；一旦循环已返回 `Timeout`/`Cancelled`，join 后复检只处理 `Ok` 状态，不改变这些错误。
- 仍然只支持前台单命令，无流式输出、后台会话或可配置上限；仅 Windows 11 x86_64 MSVC 本地实测，Unix 分支执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
