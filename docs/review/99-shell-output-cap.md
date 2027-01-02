# 99 · Shell 合并输出总量上限复核

日期：2027-01-02 · 版本：`0.3.53` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SH-01](../OPEN-ITEMS.md)；设计稿：[94 · Shell 合并输出总量上限](../94-shell-output-cap.md)。

## 一、范围

- 实现：`src/shell.rs` 新增 `MAX_TOTAL_OUTPUT_BYTES = 4 MiB`、`Error::OutputLimit` 与 `OutputBudget`；`drain` 接收 `&Arc<OutputBudget>`；`run_inner` 让 stdout/stderr 两个 drain 线程共享预算，轮询中检测超限并 `stop` 进程树，join 后再把 `Ok(status)` 降级为 `OutputLimit`。
- 接线：`src/tools.rs` 的 `SHELL` 描述与 `execute_shell` 错误映射；`src/hooks.rs` 模块文档与 `run_entry` 映射；`src/main.rs` 的 `--allow-shell` 帮助文案。
- 测试：`src/shell.rs` 新增 2 个单测并调整既有 `drain_keeps_limit_and_still_counts_all` 传入 budget；`src/hooks.rs` 新增 1 个单测；`tests/shell.py` 新增 3 个 e2e。Rust 单测 149 → 152（离线集成仍 11），Python 250 → 253，合计 410 → 416。
- 文档：新增本复核与设计稿 94；更新 `docs/22-shell-v0.md`、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md`；`THIRD-PARTY.md` 头行重新生成。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.53`；分支 `feat/0.3.53`，基线 `e6acb8a`（`0.3.52`）。

## 二、修前失败样本

- 先写新 e2e `test_combined_output_over_limit_fails_and_kills_tree`，在未修改产品代码的 `0.3.52` 二进制上运行：3.400s 失败，`AssertionError: 'exceeded 4 MiB' not found in 'Shell timed out after 3000 ms; process tree terminated'`。flood.py 向 stdout 与 stderr 各写 34 × 64 KiB（2,228,224 字节/流，合计 4,456,448 字节），再起一个睡 30 s 的子进程并睡眠 30 s；`timeout_ms=3000`。旧实现只保留每流前 32 KiB，继续读到超时，返回超时错误。
- 修前 `drain` 的 `total` 只是无上限计数，只用于截断标记；stdout 与 stderr 各自独立，没有任何合并预算或 `OutputLimit` 错误；命令写出超过 4 MiB 后仍会继续执行到退出或超时。
- 修复后同一 e2e 通过：rcc 退出 0，两个 PID 均结束，结果含 `exceeded 4 MiB` 与 `process tree terminated`，不含 `exit_code:`。本批没有为 quick-exit 路径单独构造旧二进制失败样本；它由同一实现路径与新增单测/ e2e 覆盖。

## 三、风险与决策

1. **预算作用域**：每次 `run_inner` 新建一份 `OutputBudget`，只覆盖本次命令的 stdout 与 stderr；不同 Shell 调用、不同 hook 命令、不同问题之间不共享。这样每个命令的 4 MiB 上限独立，不会因前面的命令消耗后面的额度；SH-01 只要求单次输出有界，不需要跨命令累计。
2. **原子计数与竞态**：`charge` 用 `fetch_add` 返回旧值再 `saturating_add` 求新值；两线程同时读块时，后完成的一方能观察到 `after > MAX` 并置位（即使两线程都看到超过，也只会置位）。`exceeded` 用 Release/Acquire 传播；`used` 只做统计阈值，不需要精确快照。代价是置位时合并计数可能略高于 4 MiB（最多若干在途 8 KiB 块），已在设计稿边界记录。
3. **停止读取与清理**：`drain` 在每次 `read` 前检查 `exceeded`，超限或 `charge` 失败即退出；运行循环每 10 ms 检查一次，超限调用既有 `stop`（Windows `taskkill /T /F` + `kill/wait`，Unix 进程组 `kill -KILL`）并等待 stdin writer 与两个 drain join。drain 保留上限仍是 32 KiB，因此内存不随输出增长。
4. **快速退出竞态**：命令可能在一个轮询周期内写完并退出，`try_wait` 先返回 `Ok`；join 后检查 `budget.exceeded()` 把 `Ok` 降级为 `OutputLimit`。若循环已经因取消或超时返回 `Err`，复检不覆盖它；循环内取消先于预算，预算先于 `try_wait` 与 deadline。
5. **边界与兼容**：`after > MAX_TOTAL_OUTPUT_BYTES` 才置位，所以恰好 4 MiB 成功；4 MiB 以内每流 32 KiB 保留与 `[truncated: shown/total bytes]` 格式不变，既有 `test_output_is_bounded`（70,000 + 40,000 字节）继续通过。错误返回 `Outcome::Failed`，不把超限命令的部分输出作为 `exit_code` 结果交给模型。
6. **hooks 兼容**：同一 `shell::run_with_env_input` 返回 `OutputLimit` 后，`run_entry` 映射为 `hook output exceeded 4 MiB`。PreToolUse/Stop 继续 fail-closed，PostToolUse 仍只告警一条并停止该 tool 后续 hook；既有 32 KiB stdout 截断检查未改，新单测验证 `4 MiB + 1` 的 flood 文件触发精确错误。
7. **可发现性与版本**：`SHELL` 描述（502 字节，仍 ≤512）与 `--allow-shell` 帮助明确写出 4 MiB 合并上限与终止进程树；`SHELL` 描述测试继续校验 32 KiB 与新增 4 MiB 文案。版本升至 `0.3.53`，`THIRD-PARTY.md` 头行同步；无新依赖、参数或环境变量。

## 四、实现期修正

- 本批按 TDD 先加 e2e 红灯样本，再实现并转绿；实现后未出现需要修改产品逻辑的失败。
- 格式与长度门禁：`cargo fmt` / `cargo fmt --check` 通过；`SHELL` 描述经压缩控制在 502 字节（上限 512、全部描述合计上限 3200），保留每流 32 KiB、4 MiB 合并上限与建议过滤三处语义。
- 首个新增 shell 单测直接按共享预算构造；既有 `drain_keeps_limit_and_still_counts_all` 改为传入独立的 `Arc<OutputBudget>` 并断言未超限，保持其原断言不变。

## 五、结果

- Rust：152 个单测 + 11 个离线集成 = 163（0.3.52 为 149 + 11 = 160，本批 +3 个单测）；`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 253 项（0.3.52 为 250，本批 +3 个 e2e）；`python tests/shell.py` 21 项通过；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 253 tests ... OK`（37.481s / 36.732s），`VERIFY_EXIT=0`；`scripts/coverage.py` 再跑一轮 `Ran 253 tests ... OK`（44.833s），`COVERAGE_EXIT=0`。
- 覆盖率：`scripts/coverage.py` 门禁通过，`10835/11612 lines; required 85.0%` = 93.31%（0.3.52 为 10713/11489 = 93.25%）。
- Release：`rcc --version` → `rcc 0.3.53`；`target/release/rcc.exe` 10,793,984 字节（10.29 MiB；0.3.52 为 10,799,616 字节 / 10.30 MiB）。
- 合计测试 416 项（Rust 163 + Python 253）。
- `python scripts/third_party.py --check`：`THIRD-PARTY.md` 头行 `rcc 0.3.53`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses。
- 新增测试覆盖：共享预算恰好 4 MiB（两流各一半）成功、超过 1 字节置位且两流保留受限、单流逐块 drain 边界；PreToolUse hook 超过 4 MiB 精确报错；e2e 持续洪泛在两个流分写时终止父子进程树、恰好 4 MiB 成功并保留两条 32 KiB 截断标记、快速写出 4 MiB + 1 字节后立即退出仍失败。
- 链接检查：`checked 1511 local links/anchors in 200 files; broken: 0`。

## 六、未实测与边界

- 仅在 Windows 11 x86_64 MSVC 本地实测；Unix 分支执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
- 上限是已读取字节的失败阈值，不是精确的读取截止点：两个 8 KiB 读取线程并发计数时，置位瞬间的累计值可能略高于 4 MiB；内存保留仍受每流 32 KiB 限制。
- 未单独新增 `--sandbox` 模式下的洪泛 e2e（复用同一 `run_inner` 预算与停止路径）；未单独为 PostToolUse/Stop 的新增输出上限错误写 e2e（共用 `run_entry` 映射，PreToolUse 单测验证精确文案，事件语义由既有测试锁定）。
- 未测试两个流由两个独立高速写入方同时灌入的极端并发；当前 e2e 由同一进程顺序写两流，单测覆盖两 drain 线程共享计数。
- 触发失败时不返回命令的退出码与已保留片段；不支持流式/后台、可配置上限或跨命令累计预算。
