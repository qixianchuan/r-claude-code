# 02 · 文件与会话

CR-003（P1）。旧版 `/resume` 先替换会话，下一问才检测模型不匹配并退出。`candidate` 在提交之前核对目录、服务端点和模型；启动参数不匹配返回 2，交互切换失败保留原历史与权限。验证 `test_incompatible_switch_is_transactional` 与原有 `test_wrong_provider_resume`。

CR-004（P2）。Read 返回带 BOM 原文，原有 Edit 只去掉源文件 BOM。整段匹配时现在将首个 BOM 作为文件元数据处理，规范化换行后再匹配，写回保留一个原始 BOM。测试 `test_bom_read_edit_roundtrip` 和 `test_bom_newline_matrix` 覆盖 BOM 有无、LF/CRLF、末尾换行有无、中文和 Emoji 以及跨进程恢复。

额外问题：超长审批输入被 32 字节读取上限截开后，剩余部分可能作为新问题读取。现拒绝超长确认并丢弃同一行余量，`test_long_denial_not_replayed_as_prompt` 验证请求数及目标文件状态。
