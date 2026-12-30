# 01 · 循环与副作用

CR-001（P1）。旧版在 7 次 Read 后第 8 次提出 Edit，确认后能看到 `Applied` 再看到 `Limit`，文件已经变化，调用方只得到退出码 4。仅测请求计数的 A04 无法覆盖这个组合。

`src/lib.rs::try_run` 在派发前检查剩余请求预算，最后一批含 Edit 或 Write 时全部回填 `BudgetExhausted`，保持调用配对，不发起确认。若此前成功提交过修改，后续失败或取消会打印 `Partial completion`，不自动撤销已批准的改动。

测试：`last_round_pairs_write_without_dispatch`、`test_last_turn_never_offers_write`、`test_partial_commit_warning`。只读调用沿用既有预算规则。上层脚本不应把非零状态当作没有发生修改的证据。
