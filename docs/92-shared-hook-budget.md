# 92 · 同一问题内共享 hook 总预算（HOOK-02）

日期：2027-01-02 · 版本：`0.3.51` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · HOOK-02](OPEN-ITEMS.md)。`0.2.17` 引入的顶层 `total_timeout_ms` 只限制单次 Pre/Post/Stop hook 链；本批让同一用户问题内的全部 hook 事件与同批多个调用共享一份预算，并只按 hook 进程实际运行时长扣减。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `0.3.50` 每次进入 `pre_tool_use_with_timeout` / `post_tool_use` / `stop` 都新建一个 `ChainBudget` | 同一工具批的 N 个调用各自拿到完整 `total_timeout_ms`；N 条慢 Pre hook 的最坏总耗时是 N 倍预算，`total_timeout_ms` 名不副实 |
| 2 | Pre、Post、Stop 三条链各自计时 | 同一次用户问题里，Pre 用完一份预算后 Post 与 Stop 仍可再各用一份；跨事件没有统一上限 |
| 3 | 若把共享预算直接实现成在 `Hooks::load` 时开始的单个绝对 deadline | 模型请求、工具执行与事件之间的空闲时间都会消耗预算；慢模型或长工具会让后续 hook 尚未运行就被判耗尽 |
| 4 | 需要保持既有失败语义与配置兼容 | 不能改变 Pre/Stop fail-closed、Post 只告警、`total_timeout_ms` 缺省不限与 100..=300000 校验，也不能引入新依赖或新环境变量 |

## 二、行为

1. `Hooks::load` 在构造 `Hooks` 时创建一个 `ChainBudget::new(config.total_timeout_ms)`，存入 `Hooks.budget`。同一 `Hooks` 实例内所有 PreToolUse / PostToolUse / Stop 链与同批多调用共享该预算；`Hooks` 的 `Clone` 共享同一份 `Arc<Mutex<Duration>>`。
2. `Hooks` 的生命周期是「每个用户问题」：`permissions::registry` 每次问答重新加载 `Hooks`，REPL 每次提问都会重建 registry，单次 `-p` 只有一个问题。因此每个问题都从完整的 `total_timeout_ms` 开始，问题之间不共享，也不存在跨问题/跨批累计。
3. `ChainBudget` 以 `Option<Arc<Mutex<Duration>>>` 保存剩余预算：`None` 表示未配置、不限；`Some` 在创建时初始化为 `total_timeout_ms` 毫秒。`timeout(requested_ms)` 在剩余为 0 时返回 `Err("hook chain total timeout exceeded")`；剩余小于请求值时返回 `(remaining.as_millis().max(1).min(requested_ms), true)`，否则返回 `(requested_ms, false)`。`consume(elapsed)` 用 `saturating_sub` 扣减；`check()` 在剩余为 0 时返回同一错误。
4. `run_entry` 在调用 `shell::run_with_env_input` 之前记录 `Instant::now()`，调用返回后取 `elapsed`，先 `consume(elapsed)` 再 `check()`，最后返回 hook 结果。只有 hook 命令的实际运行时长（含进程启动开销）被扣减；模型请求、工具执行与事件间空闲不计入。
5. 预算耗尽沿用既有事件语义：PreToolUse 返回 `hook chain total timeout exceeded`，被阻断调用得到 `Hook blocked: hook chain total timeout exceeded`，同批其它调用得到 `Hook blocked: batch skipped after another call's PreToolUse hook blocked: ...`，整批不执行；PostToolUse 只打印一条 `Hook warning: PostToolUse hook for <tool>: hook chain total timeout exceeded` 并停止该 tool 后续 Post hook；Stop 返回同一错误，沿用保留答案、追加 `Meta` 并在同一 8 轮预算内继续的路径。
6. 未配置 `total_timeout_ms` 时行为与 `0.3.50` 完全一致（只按每条 hook 的 `timeout_ms`，默认 5000 ms）；配置值仍须为 `100..=300000`，非法值加载即报 `Invalid hook total timeout`。
7. 版本升至 `0.3.51`；`--trust-hooks` 帮助文案、Hooks 设计与 README 中英文说明同步为「同一问题内跨事件与同批多调用共享，仅计 hook 运行时长」。不新增环境变量、配置项或依赖。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` | 全部通过；Rust 148 个单测 + 11 个离线集成（0.3.50 为 146 + 11，新增 2 个单测） |
| 专项单测 `cargo test --locked shared` | 2 passed（`chain_budget_is_shared_but_counts_only_hook_runtime`、`total_timeout_is_shared_across_events`），146 filtered |
| 专项 hooks Python 套件 | `python -m unittest discover -s tests -p 'hooks.py' -q` → `Ran 14 tests ... OK`（0.3.50 为 12 项，新增 2 项） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 250 项，Debug 与 Release 两轮均 `Ran 250 tests ... OK`（36.558s / 35.426s） |
| `python scripts/coverage.py` | 门禁通过：`COVERAGE_EXIT=0`，`10601/11376 lines; required 85.0%`（93.19%；0.3.50 为 10542/11310 = 93.21%）；本轮 Python 43.400s |
| Release | `rcc --version` 输出 `rcc 0.3.51`；`target/release/rcc.exe` 10,833,920 字节（10.33 MiB；0.3.50 为 10,785,280 字节 / 10.28 MiB） |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.51`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |
| `python C:/Users/ASUS/Desktop/code/check_links.py .` | `checked 1481 local links/anchors in 196 files; broken: 0` |
| 单测 `chain_budget_is_shared_but_counts_only_hook_runtime` | `new(Some(100))` 下 `timeout(5000) = Ok((100, true))`；等待 150 ms 后仍为 `Ok((100, true))`；克隆后 `consume(60ms)` 使 `timeout(5000) = Ok((40, true))`；再 `consume(40ms)` 后 `check()` 与 `timeout()` 均返回 `Err("hook chain total timeout exceeded")`；`new(None)` 始终不限 |
| 单测 `total_timeout_is_shared_across_events` | `total_timeout_ms=150`、PreToolUse Read 慢脚本（Windows `ping -n 3` / Unix `sleep 3`）与 Stop allow 脚本：`pre_tool_use_with_timeout(..., 5000)` 返回 `Err("hook chain total timeout exceeded")` 后，`hooks.stop("done")` 立即返回同一错误 |
| e2e `test_total_timeout_is_shared_across_batch_calls` | a.txt=`AAA`、b.txt=`BBB`，`total_timeout_ms=1400`，PreToolUse Read 的慢 allow 脚本每次 0.8 s；同批两个 Read：首个 0.8 s 通过，第二个剩余约 0.6 s 被截短超时，`results[1] == "Hook blocked: hook chain total timeout exceeded"`、`results[0]` 含 `batch skipped`，发回模型的请求体不含 `AAA`/`BBB` |
| e2e `test_total_timeout_is_shared_across_pre_and_post` | a.txt=`visible`，同一 `total_timeout_ms=1400` 且 PreToolUse/PostToolUse Read 均挂 0.8 s 慢 allow 脚本：Pre 通过，Post 告警 `Hook warning: PostToolUse hook for Read: hook chain total timeout exceeded`，工具结果仍含 `visible` |
| e2e 首跑失败记录 | 初版断言 `results[-1]['content']` 报 `TypeError: string indices must be integers, not 'str'`（mock 请求体的 tool 消息 `content` 是字符串）；改为直接断言 `results[-1]` 后 `Ran 14 tests ... OK` |

## 四、为什么不是别的做法

- **共享预算挂在 `Hooks` 实例，而不是进程级静态变量**：`Hooks` 的生命周期正好是一个用户问题（registry 每次问答重新加载）；放在实例里，问题之间天然隔离，每个问题重新开始一份完整预算，`Clone` 通过 `Arc` 共享同一池。
- **只扣 hook 实际运行时长，而不是共享一个从加载时开始的绝对 deadline**：绝对 deadline 会把模型请求、工具执行和事件间等待都算进 hook 预算；慢模型或长工具之后，Stop hook 还没运行就会被判超时，违背 `total_timeout_ms` 限制「hook 累计耗时」的初衷。用 `Instant` 只包住 `shell::run_with_env_input`，才能让预算只反映 hook 自身成本。
- **保持 Pre/Stop fail-closed、Post 只告警一条的既有语义**：这些行为已有单测与 e2e 锁定，本批只改变预算作用域与计时方式；错误文案 `hook chain total timeout exceeded` 不变，用户与既有文档无需重新学习失败表现。
- **不做跨问题/跨批总预算**：跨问题没有自然的持有者，需要持久化状态或新配置；`HOOK-02` 的其余边界（异步 hooks、额外事件、UI 开关）仍留待后续批次。
- **不引入新依赖**：只用标准库 `Arc<Mutex<Duration>>`，不增加 Cargo 依赖或构建复杂度。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/hooks.rs:81` | `Hooks` 新增字段 `budget: ChainBudget` |
| `src/hooks.rs:163` | `Hooks::load` 创建 `let budget = ChainBudget::new(config.total_timeout_ms);` 并存入 `Self` |
| `src/hooks.rs:353` | `struct ChainBudget { remaining: Option<Arc<Mutex<Duration>>> }`（derive `Clone, Debug, Default`） |
| `src/hooks.rs:365` | `ChainBudget::timeout`：剩余为 0 报错；不足请求值时返回截短超时与 `capped=true` |
| `src/hooks.rs:380` | `ChainBudget::consume`：`saturating_sub(elapsed)` |
| `src/hooks.rs:387` | `ChainBudget::check`：剩余为 0 返回 `CHAIN_BUDGET_EXCEEDED` |
| `src/hooks.rs:428` | `run_entry` 在 `shell::run_with_env_input` 前记录 `Instant::now()`，返回后 `consume(elapsed)` 并 `check()` |
| `src/hooks.rs` | `pre_tool_use_with_timeout` / `post_tool_use` / `stop` 不再各自创建预算，统一传入 `&self.budget` |
| `src/hooks.rs:946` | 单测 `chain_budget_is_shared_but_counts_only_hook_runtime`；`:965` `total_timeout_is_shared_across_events` |
| `src/main.rs:457` | `USAGE` 的 `--trust-hooks` 行改为问题内共享语义与仅计 hook 运行时长 |
| `tests/hooks.py:200` | helper `slow_allow_hook`；`:208` `test_total_timeout_is_shared_across_batch_calls`；`:234` `test_total_timeout_is_shared_across_pre_and_post` |
| `docs/26-hooks-v0.md` / `docs/38-hook-total-timeout.md` | 追加 0.3.51 后续变更说明，更新预算语义、实现位置与已知边界 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.50` → `0.3.51`；`THIRD-PARTY.md` 头行同步 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；Rust 单测 148、离线集成 11。
- 同批多个调用共享一个 `total_timeout_ms`：首个慢 Pre hook 消耗预算后，后续调用被截短或立即阻断，整批不执行。
- 同一问题的 Pre 与 Post（以及 Stop）共享预算：Pre 消耗后 Post 在剩余预算内运行，耗尽时只告警并停止该 tool 后续 Post hook。
- 预算只按 hook 实际运行时长扣减；模型/工具/事件间空闲不消耗预算，未配置时行为不变。
- `python scripts/verify.py` 退出 0：12 个文件 250 项，Debug 与 Release 两轮通过；`python scripts/coverage.py` 通过 85% 门禁，本批 10601/11376 = 93.19%。
- Release `rcc --version` 为 `rcc 0.3.51`；`THIRD-PARTY.md` 头行已同步且 `--check` 通过。

## 七、已知边界

- 共享范围仅限同一用户问题（同一个 `Hooks` 实例）；每次提问重新加载 `Hooks` 并重置预算，不跨问题、不跨批累计。
- 只扣 hook 命令实际运行时长（含进程启动开销）；模型请求、工具执行与事件间等待不计入。hook 自身阻塞到超时的时间照常扣减。
- Pre/Post 仍同步串行执行，Ctrl+C 需等当前 hook 批次或共享预算结束；不支持异步 hooks、并发 hook、额外事件或 UI 开关。
- 当前所有 hook 串行执行，`timeout()` 读取与 `consume()` 扣减不在同一个临界区；如果将来引入并行 hook，需要改为预算预留或原子扣减，避免多个 hook 同时按同一剩余预算获批。
- 未配置 `total_timeout_ms` 时不限；最小预算 100 ms，极短预算下 Windows 进程启动开销可能直接触发耗尽，属于预期 fail-closed 行为。
- 仅在 Windows 11 x86_64 MSVC 本地实测；Unix 分支执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
