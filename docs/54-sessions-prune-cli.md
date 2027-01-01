# 54 · 命令行 `rcc sessions prune KEEP`（STORE-02 第三批）

日期：2026-12-31 · 版本：`0.3.13` · 平台：Windows x86_64 MSVC（实测）

> 后续变更（`0.3.18`）：新增 `rcc sessions prune KEEP --dry-run` 预览（只报告计数、不删除文件，忙碌跳过同口径）。详见 [59 · `sessions prune --dry-run`](59-sessions-prune-dry-run.md)；`0.3.46`：支持 `--older-than DAYS`（1..=36500）按龄过滤，见 [87](87-session-prune-older-than.md)。

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **STORE-02**。`0.3.11` 的 `/sessions prune KEEP` 只在交互 REPL 中可用，无法在脚本或计划任务里非交互清理旧会话。本批将同一逻辑暴露为 `rcc sessions prune KEEP`。

## 行为

- 语法：`rcc sessions prune KEEP`，`KEEP` 为 `0..=100000` 的十进制非负整数；缺参、非数字、负号、超上限或多余参数返回 `USAGE`（退出码 2），不删除任何文件。
- 行为：直接调用 `session::prune(KEEP, None)`，范围仍为 `session::list()` 返回的**当前工作目录**有效会话（最近优先）；保留最近 `KEEP` 个，其余逐 id `try_lock` 后删除 `{id}.jsonl`；锁忙跳过并计入 `skipped busy`，不删 `.lock`、检查点、损坏文件或其他目录会话。
- 输出：成功在 stdout 打印 `Removed N sessions (kept K, skipped S busy)` 并退出码 0；`list()`/锁/删除错误经 `repl::start` 错误路径打印到 stderr，退出码 2。
- 与交互 `/sessions prune` 的唯一差异：CLI 调用没有「当前会话」可保护（`current = None`）；若某会话正被其他进程持有锁，会作为 `skipped busy` 保留。
- `USAGE` 增加 `rcc sessions prune KEEP` 与 `KEEP 0..=100000, busy sessions skipped` 说明；斜杠命令数仍为 17（CLI 子命令扩展）。

## 为什么不是别的做法

- **复用 `session::prune`**：清理规则（当前目录过滤、最近优先、锁忙跳过、不删 `.lock`）保持单一实现，CLI 只做参数解析与输出。
- **不提供交互确认**：与 REPL 子命令保持一致，便于脚本调用；`KEEP` 为必填并把危险边界写入 USAGE/文档；`0.3.18` 另提供 `--dry-run` 计数预览。
- **不传“当前会话”**：CLI 是一次性进程，没有交互会话概念；误以为最近会话是当前会话会导致错误保护；活跃会话由会话锁保护即可。
- **失败走退出码 2**：与 `rcc sessions`/CLI 参数错误一致，不新增退出码。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/repl.rs` | `start` 开头分派 `sessions`：列表、`prune KEEP` 校验并调用 `session::prune(keep, None)`、其它参数 `USAGE` | `repl::start`(177 起) |
| `src/main.rs` | `USAGE` 增加 `rcc sessions prune KEEP` 与忙碌跳过说明 | `USAGE`(439-440) |
| `tests/session.py` | 非交互 `sessions prune 1` 清理旧会话、非法参数退出码 2 且不删除 | `test_sessions_prune_cli` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.12` → `0.3.13`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Python 新增 1 项（`tests/session.py`，session 共 46 项）：
  - `test_sessions_prune_cli`：创建 `old-a`/`old-b`/`new-c` 三个会话后运行 `rcc sessions prune 1`，stdout 含 `Removed 2 sessions (kept 1, skipped 0 busy)`，日志剩 1 个；`rcc sessions` 输出含 `\t1\tnew-c` 且不含 `old-a`；`rcc sessions prune`、`rcc sessions prune x`、`rcc sessions prune 100001` 均退出码 2、stderr 含 `rcc sessions prune KEEP`，日志数保持 1。
  - 既有 REPL `/sessions prune` 两项（保留最新/保护当前/忙碌跳过）与导出、保存重试、恢复测试全部回归通过。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **108 单测 + 11 离线集成 = 119**，Python 各 **214**，合计 **333**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio10 network40 providers16 rules9 search6 session46 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8209/8863 = 92.62%**（`0.3.12` 为 8196/8849 = 92.62%；`repl.rs` 519 行/66 未覆盖 = 87.28%，`main.rs` 417 行/28 未覆盖 = 93.29%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.13`，`rcc.exe` **10,727,936 字节（10.23 MB）**（`0.3.12` 10,695,168 字节，+32,768 / +0.31%）。
- 真实模型：未运行 `accept_real.py`（凭据不入库）；最近真实记录仍为 `0.3.2` 的 8/8。

## 已知边界（STORE-02 残留）

- CLI `KEEP=0` 会删除当前目录所有非忙碌有效会话且不可恢复；无交互确认提示（`0.3.18` 起可先用 `--dry-run` 预览计数）。
- CLI 没有“当前会话”保护（`current=None`）；最近一次交互会话若超出 `KEEP` 且已退出，会被当作旧会话删除；活跃会话由 `try_lock` 跳过。
- 仅处理当前目录可校验的有效会话；损坏/旧格式 `.jsonl`、其它目录、`.lock`、检查点不动。
- 多会话删除中途 IO 错误不回滚已删部分；`.lock` 残留需手动清理或后续安全回收。
- STORE-02 其余项（旧超限日志迁移工具、自动过期/压缩归档、保存到替代路径并恢复、导出格式可回导/流式写出、外改后重试恢复、部分保存尾行策略、检查点写失败策略）仍未实现。
