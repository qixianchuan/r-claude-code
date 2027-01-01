# 59 · `sessions prune --dry-run`（STORE-02 第五批）

日期：2026-12-31 · 版本：`0.3.18` · 平台：Windows x86_64 MSVC

> 后续变更（`0.3.46`）：`--dry-run` 可与 `--older-than DAYS` 组合（KEEP 后任意顺序）按最后一条记录时间预览；详见 [87](87-session-prune-older-than.md)。

`rcc sessions prune KEEP`（`0.3.13`）已可脚本化清理旧会话，但调用即删除。本批增加 `--dry-run` 预览：与真实清理使用同一套选择/加锁逻辑，只统计将删除、保留、跳过的数量，不删除 `.jsonl`。

## 用法

```powershell
rcc sessions prune 5 --dry-run
# Would remove 2 sessions (kept 5, skipped 0 busy)
rcc sessions prune 5
# Removed 2 sessions (kept 5, skipped 0 busy)
```

- 仅支持 `rcc sessions prune KEEP --dry-run`；`--dry-run` 放在 `KEEP` 前、缺少参数或非法值返回 `USAGE`（退出码 2）。
- 交互 `/sessions prune KEEP` 默认行为不变（仍直接删除）；`0.3.19` 起交互侧也支持 `/sessions prune KEEP --dry-run`，见 [60](60-interactive-prune-dry-run.md)。
- 输出计数口径与真实 `prune` 相同：`removed` 为将删除数（dry-run）或已删除数；`kept = 总数 - removed` 为清理后会剩余的数量（含 `KEEP` 保留项与忙碌跳过项）；`skipped` 为锁定跳过的忙碌会话数。
- 只输出计数，不列会话 ID/标题；不修改 `.jsonl`，不创建会话目录。

## 实现

`src/session.rs`：

```rust
pub fn prune(keep: usize, current: Option<&str>) -> Result<(usize, usize, usize)> {
    prune_mode(keep, current, false)
}
pub fn prune_dry_run(keep: usize, current: Option<&str>) -> Result<(usize, usize, usize)> {
    prune_mode(keep, current, true)
}
fn prune_mode(keep: usize, current: Option<&str>, dry_run: bool) -> Result<(usize, usize, usize)>
```

- 选择顺序、`index < keep` / `current` 保护、`Log::lock` 探测忙碌、错误传播与 `prune` 完全共用。
- `dry_run=true` 时对候选同样 `try_lock`：能加锁的计入 `removed` 但跳过 `remove_file`；`Session busy` 计入 `skipped`。因此忙碌跳过在预览与真实清理中一致。

`src/repl.rs`：新增 `prune_cli(keep, dry_run)`，`sessions prune KEEP [--dry-run]` 两分支共用参数校验（`0..=100000`）与计数输出，仅动词 `Removed` / `Would remove` 不同。

`src/main.rs`：`USAGE` 更新为 `rcc sessions prune KEEP [--dry-run]`，并说明 `--dry-run` 只报告计数。

## 边界

- **快照非承诺**：dry-run 与随后的真实执行之间会话可能新增/删除/被占用；预览只是当时状态，最终以真实执行输出为准。
- **锁探测沿用既有副作用**：dry-run 会对候选执行 `Log::lock`（可能触碰/创建 `.lock` 文件），与真实清理一致；不删除 `.jsonl`、不修改内容。
- 不列出将被删除的会话 ID/标题，仍不提供交互确认；自动过期/归档、旧日志迁移等其余 STORE-02 边界不变。

## 测试与实测

- `tests/session.py::test_sessions_prune_cli_dry_run`：3 个会话保留 1 时 dry-run 输出 `Would remove 2 sessions (kept 1, skipped 0 busy)` 且仍 3 个文件；锁定最旧会话时 dry-run 输出 `Would remove 1 sessions (kept 2, skipped 1 busy)` 且文件不变，真实清理同口径 `Removed 1 sessions (kept 2, skipped 1 busy)`；释放锁后 dry-run/真实清理各移除 1 个；非法 flag（`--bad`、`--dry-run` 在 `KEEP` 前）退出码 2。
- 全量 `python scripts/verify.py`（Debug/Release）通过：Rust **119（108 单测 + 11 离线集成）+ Python 216 = 335**。
- `python scripts/coverage.py`：LLVM 行覆盖 **8302/8968 = 92.57%**（门槛 85% 通过）。
- Release `rcc.exe` **10,701,824 字节（10.21 MB）**，`rcc --version` = `0.3.18`。
- 真实模型未重跑（验收受外部条件阻塞：HTTP 429/403；凭据与采购信息不入库；最近真实通过仍为 `0.3.2` 8/8）。
