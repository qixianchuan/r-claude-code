# r-claude-code

用 Rust 开发终端编程助手。以 [j-claude-code](https://gitee.com/qixianchuan/j-claude-code) 的行为和回归案例为参考，先在本地验证一轮完整的模型与工具交互。

**当前：M1 离线演示。** 固定问题 → 模拟模型请求读取 a.txt → 内存工具返回内容 → 模型根据结果回答。无第三方依赖，不需要 API Key。尚未接入真实模型、磁盘工具或 Ctrl+C。

安装 Rust stable（2024 edition）后，在仓库根目录运行：

```sh
cargo run --locked --offline -- demo
```

预期正文：`蓝色`。Windows 已构建时可直接运行 ` .\target\debug\rcc.exe demo`。本机独立工具链未修改 PATH；如需在当前 PowerShell 会话使用，先执行：

```powershell
$env:RUSTUP_HOME = "$env:LOCALAPPDATA\rcc-dev\rustup"
$env:CARGO_HOME = "$env:LOCALAPPDATA\rcc-dev\cargo"
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
```

## 阅读顺序

1. [学习笔记：从一次工具调用学习 Rust](docs/01-learning.md) — 追踪数据归属、取消时机和异常响应。
2. [分阶段实施计划](docs/02-plan.md) — 每阶段的范围、取舍和完成条件。
3. [验收案例](docs/03-acceptance.md) — 先约定预期行为，实现后逐项验证。
4. [Java、Codex 和 Goose 源码比较](docs/04-research.md) — 等待工具执行时如何取消。
5. [M1 需求规格](docs/05-srs.md) — 输入输出、轮数和异常规则。
6. [架构决策记录](docs/06-adr.md) — 设计选择与重新评估条件。

每轮按「学习 → 规划 → 实现 → 测试」推进。源码从 [CLI](src/main.rs) 进入[运行循环](src/lib.rs)，用[离线测试](tests/offline.rs)核对。下一轮先学习 SSE 分帧与等待首帧期间的取消，再接入本地模拟服务。
