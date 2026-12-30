# 10 · 损坏检查点恢复

CR-011（P1）：在临时目录生成编辑检查点，移除 `before` 字段。旧版把缺失值解析为 None，预览显示 `DELETE a.txt`；仍需用户批准才会真的删除。复现仅预览，未确认删除。

新格式把持久化 Checkpoint 与运行时 Plan 分开。`before` 必须出现，`after` 必须是字符串，新增 `operation` 核对 Edit/Create，预览前验证长度、NUL、目标、未知字段和文件类型。旧记录缺少 operation 时仍按显式 before 区分，显式 null 表示原文件不存在。格式校验不能鉴别内容是否遭人为篡改。`test_damaged_checkpoint_cannot_turn_edit_into_delete`、`test_legacy_checkpoints_require_explicit_before` 与既有创建撤回、替换失败用例共同验证。
