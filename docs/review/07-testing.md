# 07 · 测试有效性

基线 `a731739` 在临时目录和本地 HTTP 模拟服务上验证六个失败：`test_last_turn_never_offers_write`、`test_bom_read_edit_roundtrip`、`test_refusal_is_visible_in_history`、`test_empty_answer_not_committed`、`test_incompatible_switch_is_transactional`、`test_pipe_last_task_failure`。修复后逐项重跑。新增预算、拒答与混合工具、截断、状态重置、编码矩阵和审批取消组合测试。

旧管道用例曾用 `check=True` 接受断流退出 0。本轮明确改为状态 3，同时保留不打印预览、不保存历史的断言。测试不得以仅修改期望值代替行为复现。覆盖率门禁只能反映代码执行范围，不能验证动作顺序和文件最终字节。
