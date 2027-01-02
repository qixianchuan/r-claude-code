# 97 · 同一问题内共享 hook 总预算复核

日期：2027-01-02 · 版本：`0.3.51` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · HOOK-02](../OPEN-ITEMS.md)；设计稿：[92 · 同一问题内共享 hook 总预算](../92-shared-hook-budget.md)。

## 一、范围

- 实现：`src/hooks.rs` 的 `Hooks` 新增 `budget: ChainBudget`，`Hooks::load` 创建一个共享预算；`ChainBudget` 改为 `Option<Arc<Mutex<Duration>>>`，新增 `consume()`，`timeout()` / `check()` 基于剩余预算；`pre_tool_use_with_timeout` / `post_tool_use` / `stop` 统一传入 `&self.budget`；`run_entry` 仅按 hook 实际运行时长扣减。
- 输入/帮助：`src/main.rs` 的 `--trust-hooks` 帮助文案说明 `total_timeout_ms` 在同一问题内跨全部 hook 事件与同批调用共享、只计 hook 运行时长；不新增参数或环境变量。
- 测试：`src/hooks.rs` 新增 2 个单测；`tests/hooks.py` 新增 helper `slow_allow_hook` 与 2 个 e2e；Python 总数 248 → 250，Rust 单测 146 → 148。
- 文档：新增本复核与设计稿 92；更新 `docs/26-hooks-v0.md`、`docs/38-hook-total-timeout.md`、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md`；`THIRD-PARTY.md` 头行重新生成。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.51`；分支 `feat/0.3.51`，基线 `d6a07f0`（`0.3.50`）。

## 二、修前失败样本

- `0.3.50` 的 `pre_tool_use_with_timeout` / `post_tool_use` / `stop` 各自执行 `let budget = ChainBudget::new(self.config.total_timeout_ms);`，每进入一条链就新建一个带 `Instant::now() + total` 的绝对 deadline。
- 修前同批两个 Read 调用各挂 0.8 s 的慢 Pre hook、`total_timeout_ms=1400`：每个调用各自得到完整 1.4 s 预算，两个 hook 都通过（累计 hook 运行约 1.6 s，超过配置的 1.4 s），整批继续执行并读取 `AAA`/`BBB`；新版首个 0.8 s 消耗预算后第二个仅剩约 0.6 s，被截短超时，整批不执行。
- 修前 Pre 与 Post 各挂 0.8 s 慢 hook、`total_timeout_ms=1400`：Pre 链与 Post 链各有一份 1.4 s 预算，Post 不会告警；新版 Pre 消耗后 Post 只剩约 0.6 s，触发 `Hook warning: PostToolUse hook for Read: hook chain total timeout exceeded`。
- 本批未单独重建 `0.3.50` 二进制复跑这两个新 e2e；修前差异基于旧代码路径推演（旧代码每个事件/每次调用都新建 `ChainBudget`，且无 `consume()`）。

## 三、风险与决策

1. 共享范围定为「同一用户问题」：`permissions::registry` 每次问答重新加载 `Hooks`，REPL 每次提问都重建 registry，`-p` 只有一个问题；把预算放在 `Hooks` 实例里可让每个问题重置，不同问题互不影响。
2. 共享方式使用 `Arc<Mutex<Duration>>` 而不是静态全局：`Hooks` 仍可 `Clone`（子注册表等）且共享同一池；`Mutex` 毒化时用 `unwrap_or_else(|error| error.into_inner())` 取回内部值，不让一次 panic 让后续 hook 预算失效。
3. 只扣 hook 运行时长：`run_entry` 用 `Instant::now()` 包住 `shell::run_with_env_input`，返回后 `consume(elapsed)` 再 `check()`；这样共享预算不会因慢模型或长工具在 hook 未运行时被误判耗尽，错误/超时路径也照常扣减。
4. 保留失败语义：Pre/Stop fail-closed、Post 只告警一条并停止该 tool 后续 Post hook、错误文案 `hook chain total timeout exceeded` 与批量跳过文案均未改动；既有 4 个 total_timeout 单测和 e2e 继续通过。
5. 保持配置兼容：`total_timeout_ms` 缺省仍为 `None`（不限），范围仍为 `100..=300000`，非法值在加载时以 `Invalid hook total timeout` 拒绝；不新增环境变量或依赖。
6. 并发边界：当前所有 hook 在单个问题内串行执行，`timeout()` 读取与 `consume()` 扣减之间不会插入另一个 hook；若未来并行执行 hook，需要改为原子预留或把超时与扣减放进同一临界区。已在设计稿已知边界记录。
7. 版本与文档同步：版本升至 `0.3.51`；`THIRD-PARTY.md` 只更新头行版本；`docs/38` 与 `docs/26` 追加 0.3.51 后续变更说明，避免旧「每链独立」描述与实现不一致。

## 四、实现期修正

- `cargo fmt --check` 首跑失败：`src/hooks.rs` 三处锁链折行不符合 rustfmt；执行 `cargo fmt` 后通过。
- 聚焦单测首次命令 `cargo test --locked chain_budget total_timeout_is_shared` 失败：cargo test 只接受单个过滤词，报 `error: unexpected argument "total_timeout_is_shared" found`；改为 `cargo test --locked shared`，2 passed。
- hooks e2e 首跑 1 个错误：`test_total_timeout_is_shared_across_pre_and_post` 中断言 `results[-1]["content"]` 触发 `TypeError: string indices must be integers, not "str"`，因为 mock 请求体里 tool 消息的 `content` 本身就是字符串；改为 `self.assertIn("visible", results[-1])` 后重跑 `Ran 14 tests ... OK`。
- 修正测试断言后实现逻辑未再改动；`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`python scripts/verify.py`、`python scripts/coverage.py` 均全绿。

## 五、结果

- Rust：148 个单测 + 11 个离线集成 = 159（0.3.50 为 146 + 11 = 157，本批 +2 个单测）；`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 250 项（0.3.50 为 248，本批 +2 个 e2e）；hooks 专项 14 项通过；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 250 tests ... OK`（36.558s / 35.426s），`VERIFY_EXIT=0`；`scripts/coverage.py` 再跑一轮 `Ran 250 tests ... OK`（43.400s），`COVERAGE_EXIT=0`。
- 覆盖率：`scripts/coverage.py` 门禁通过，`10601/11376 lines; required 85.0%` = 93.19%（0.3.50 为 10542/11310 = 93.21%）。
- Release：`rcc --version` → `rcc 0.3.51`；`target/release/rcc.exe` 10,833,920 字节（10.33 MiB；0.3.50 为 10,785,280 字节 / 10.28 MiB）。
- 合计测试 409 项（Rust 159 + Python 250）。
- `python scripts/third_party.py --check`：`THIRD-PARTY.md` 头行 `rcc 0.3.51`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses。
- 新增测试覆盖：共享池只扣运行时长（含 clone 共享与不限模式）、跨事件共享（Pre 耗尽后 Stop 立即失败）、同批多调用共享（整批跳过且不泄露文件内容）、Pre/Post 共享（Post 只告警且工具结果保留）。
- 链接检查：`checked 1481 local links/anchors in 196 files; broken: 0`。

## 六、未实测与边界

- 仅在 Windows 11 x86_64 MSVC 本地实测；Unix 分支执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
- 共享预算仅限同一用户问题（同一个 `Hooks` 实例）；跨用户问题/跨批任务总预算仍不支持，每次提问重新加载并重置预算。
- 只扣 hook 命令实际运行时长（含进程启动开销）；模型请求、工具执行与事件间等待不计入。最小预算 100 ms，Windows 进程启动开销可能直接触发耗尽。
- Pre/Post 同步串行执行，Ctrl+C 仍需等待当前 hook 批次或共享预算结束；异步 hooks、额外事件、UI 开关、并发 hook 仍不支持。
- 当前串行执行下 `timeout()` 与 `consume()` 之间不存在并发调用；未来若并行化 hook，需要重新设计预算预留/原子扣减。
