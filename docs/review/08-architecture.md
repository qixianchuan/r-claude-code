# 08 · 架构与发布

CR-010（P3）。把项目技能来源、手动压缩模式与文件参数归入 `Scope`，成功切换模型、清空、恢复会话时统一恢复默认值。模型选择和运行时仍按各自生命周期管理；失败切换不清空旧状态。

库接口迁移：`Call { id, tool, argument }` 变为 `Call { id, input: ToolInput::Read(path) }` 等变体，使用 `kind()` 取类型。新增 `Message::AnnotatedBatch`、`Stop::ToolsWithText` 和 `Outcome::BudgetExhausted`，穷尽匹配需更新。CLI 变化见 [03](03-provider-terminal.md)。

打包脚本原来只包含 docs 顶层，现递归加入审查报告。交付前检查 ZIP 目录、校验文件、解压后的版本与演示。远程 CI 和签名不属于本机验收。
