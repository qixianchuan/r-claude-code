# 17 · 请求预算的精确边界

基线 `cargo mutants --bin=rcc` 对 `fit` 的两处变异中，末尾 `cost > limit` 改为 `>=` 被捕获；识别 Edit 的 `==` 改为 `!=` 未被捕获。此前 Python `test_no_partial_edit_read` 已覆盖实际网络边界，但它不在 cargo 单测范围内。

新增 `exact_capacity_and_one_over`：1024 窗口可用 896，框架与用户消息占 12，分别提交 883、884、885 个中文字符。`only_edit_requires_the_complete_read` 用同一份 5000 字节工具结果切换 Read 和 Edit Schema，断言前者缩短一次、后者返回 ContextFull。复测口径见 [24](24-release.md)。
