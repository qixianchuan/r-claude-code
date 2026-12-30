# 06 · 预算和历史一致性

复核 `provider.rs`、`context.rs`、`anthropic.rs`。工具轮文字放回共同的 assistant 消息后再估算，Anthropic 编码时还原文本块顺序。`test_mixed_text_and_call` 验证文字和 ID；`test_ordered_text_blocks` 验证前后顺序；`test_mixed_text_counts_toward_budget` 验证 1024 窗口下超长混合文字不会进入第二次请求。

作用范围是本次任务的模型回放；跨进程 JSONL 仍仅存最终问答，不追加中间工具原文。估算未涵盖各模型精确模板开销。当前预算在构造请求前检查，不能保证已发生的工具副作用自动回滚。
