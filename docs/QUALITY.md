# 质量检查与发布约定

先查[当前未结事项](OPEN-ITEMS.md)，再查[历史审查索引](review/00-index.md)。复现使用合成输入、临时用户目录和本机模型服务。修改文件的用例需同时核对退出状态、审批、最终字节和检查点；恢复用例检查下一次真实发送的消息。覆盖率不能替代这些断言。

1. `python scripts/verify.py`：检查格式、严格 Clippy、Rust 测试、Debug 与 Release 端到端回归。
2. Windows 安装 pywinpty 后执行 `python scripts/pty_smoke.py`；设置 `RCC_TEST_RELEASE=1` 可复测 Release。检查 ESC 中断后仍可输入，以及取消新建审批后文件不存在。
3. 安装 `llvm-tools-preview`，设置 `RCC_COVERAGE_PTY=1` 后运行 `python scripts/coverage.py`。门禁默认 85% 行覆盖；`--check-only` 仅用于检查已有报告。未装 pywinpty 时省略该环境变量并单列口径。
4. `python scripts/package.py`：Windows x64 构建、解压、版本与离线演示检查。核对本地 ZIP 和同名 SHA-256 文件；未经发布验收不上传正式附件。
5. 按 [15 定向变异测试](review/15-mutation.md) 复核 Agent Loop。仅用可构建且完成测试的变异核算结果。报告分别记录遗漏、超时与无法编译的样本。
6. [第三批定向变异与验收](review/24-release.md) 提供四模块前后对照。使用 [多轮资源采样](review/23-soak.md) 验证同一进程连续问答。发布脚本需要 Git 仓库和 PATH 中可用的 git。

本次 CLI 有退出码变化，Rust 库有破坏性 API 变更，详见 [03](review/03-provider-terminal.md) 与 [08](review/08-architecture.md)。工程测试不使用真实模型密钥。历史学习文档是版本快照，当前用法以 README 为准。
