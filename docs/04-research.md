# 04 · 一轮工具调用由谁负责？

2026-12-30，按提交固定阅读范围。下列结论来自源码抽读，没有构建或运行三个上游项目。三份根 LICENSE 均为 Apache-2.0；本次仅记录设计观察，独立编写代码。若日后引入上游文件，先核对文件头、NOTICE 和第三方许可，保留所需声明并标明修改。新仓库许可证已由项目所有者确定为 MIT OR Apache-2.0（见根目录 `LICENSE-MIT` 与 `LICENSE-APACHE`）。

## 以“第二个工具还在等待时取消”为例

1. **Java**（`0108793`）：`AgentLoop.java:902–941` 在工具边界检查取消，预检后收集可并行项，按索引存放结果。`AgentLoopToolPhaseCancelTest` 要求已执行项保留、未执行项补齐。`AgentLoop.java:291–295` 为异常停因补错误结果。这里最重要的可观察对象是下一次模型请求里的历史。详见[手推案例](01-learning.md)。
2. **Codex**：[router.rs L292](https://github.com/openai/codex/blob/cfbdbdcc4a6308425c91e70d30fca332f1bdd530/codex-rs/core/src/tools/router.rs#L292) 判断调用能否并行；[parallel.rs L337–365](https://github.com/openai/codex/blob/cfbdbdcc4a6308425c91e70d30fca332f1bdd530/codex-rs/core/src/tools/parallel.rs#L337-L365) 等待就绪后，可并行项拿共享读锁，独占项拿写锁，等待过程接受取消。读锁描述调度资格，不能据此推断文件访问权限。未来并发测试要覆盖等待期间取消，不能只测执行中取消。
3. **Goose**：[active_run.rs](https://github.com/block/goose/blob/250d77def390b48065d22aa8841e1404361b69d8/crates/goose/src/agents/active_run.rs#L38) 通过会话定位运行和取消令牌；[ToolAccess](https://github.com/block/goose/blob/250d77def390b48065d22aa8841e1404361b69d8/crates/goose/src/agents/tool_execution.rs#L11-L17) 将取消传入调用；[状态机模块](https://github.com/block/goose/blob/250d77def390b48065d22aa8841e1404361b69d8/crates/goose/src/agents/state_machine/mod.rs) 分离推理、工具、审批、重试。多会话服务需要定位运行；当前单次 CLI 直接给一次运行传取消信号即可。

## 推导与反例

若直接在收到第一个工具时执行，后面再收到相同 ID 已无法撤销前一次副作用。故先验证整轮 ID，再派发。若工具 a 完成时取消并立即退出循环，则 b 缺结果。故继续遍历生成取消记录，停止实际派发。若取消信号全局复用，下一次运行可能直接退出；信号归本次调用所有。

Rust 练习：模型借用历史切片，返回拥有所有权的轮次；结束借用后再追加历史。工具只借用调用，返回拥有所有权的字符串。借助 `FnMut` 可用闭包保存模拟模型计数；确定性测试用 `Cell<bool>` 在工具返回前发信号，不靠休眠。未来跨线程时重新评估 `Send` 和取消机制。
