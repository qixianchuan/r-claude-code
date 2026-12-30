# 15 · Agent Loop 定向变异测试

使用 `cargo-mutants 27.1.0` 官方 Windows x64 发行程序，安装在临时工具目录，使用 GitHub release 提供的 SHA-256 校验下载件。默认临时副本模式，不原地修改当前工程。

```powershell
cargo mutants --no-shuffle -f src/lib.rs -F 'in try_run' -o target -t 180 --cargo-test-arg=--test=offline
```

范围限定 `try_run` 的比较、逻辑运算、预算递减和分支删除。`a04_budget` 在请求次数超限时立即失败，避免错误递增导致测试失控；新增终态可见性和倒数第二轮允许写入的边界断言。该命令只跑 `tests/offline.rs`，不代表全仓库变异得分。`target/mutants.out/` 为本地输出，不纳入发行物。

实测：未变异基线构建 106 秒、测试 4 秒；选取 13 个变异，13 个均被测试捕获，遗漏 0、超时 0、无法构建 0。工具报告总耗时约 6 分钟。没有把变异样本重复计入常规测试数量。
