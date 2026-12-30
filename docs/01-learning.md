# 01 · 从一次工具调用学习 Rust

参考：`j-claude-code` 本地 master 指针 `0108793eb9b664639882b2c0794248519cd0f2ba`。以下是源码与文档阅读笔记，未运行 Java 测试。生产路径相对 `src/main/java/dev/jclaudecode/`，测试路径相对 `src/test/java/dev/jclaudecode/`。

## 先手推一轮对话

临时目录只有 `a.txt`，内容为 `蓝色`。用户问「文件里是什么颜色？」

1. 模型第一轮分段发出工具参数，最终要求 `Read(id=c1, file_path=a.txt)`。参数没收完整时，读文件次数必须为零。
2. 确认本轮完整、停因允许执行、路径获准后，读取一次。历史里追加助手调用和同 ID 的结果 `蓝色`。
3. 第二轮模型收到这段历史，回答 `蓝色`。终端展示增量，但历史只保留一份定稿。工具参数和调试日志不混入正文。

把第 1 步停因换成 `end_turn` 会怎样？Java 的 `loop/AgentLoopOrphanToolUseTest.java` 记录过这种兼容问题。已定稿的调用需要同 ID 错误结果，禁止执行。若连接中断、连 ID 都没组装完整，则丢弃未提交的草稿，不凭空生成 ID。这两种情况要分开测。

## 三个设计问题

| 阅读入口 | 观察 | Rust 设计推论 | 检查理解的练习 |
|---|---|---|---|
| `llm/ChatProvider.java`、[所有权](https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html) | 文本增量与整轮结果分开，调用方历史只读 | 由一次运行独占历史；协议适配器拥有组装中的缓冲区，返回完整轮次；展示层只收事件 | 画出第一轮失败时哪些数据可以释放，哪些仍属会话 |
| `loop/AgentLoop.java:902–941`、`loop/AgentLoopToolPhaseCancelTest.java`、[Tokio select!](https://docs.rs/tokio/latest/tokio/macro.select.html#cancellation-safety) | Java 在工具边界检查取消，按原位置回填结果。select! 未胜出的分支可能被丢弃 | 先串行执行；取消后停止派发。不可随意丢弃写入中的 future。并发化时保留原始索引 | 两个调用 a、b，a 完成时触发取消，手写下一次请求允许携带的历史 |
| [Tokio 子进程](https://docs.rs/tokio/latest/tokio/process/struct.Command.html#method.kill_on_drop) | 丢弃子进程句柄默认不会终止进程 | Shell 单独立项；明确谁负责终止、回收、排空输出及处理后代进程 | 在 Windows 与 Linux 分别设计超时后验证无遗留进程的集成测试 |

练习核对：失败时释放本轮草稿，保留已提交历史；取消时 a 保留真实结果，b 有同 ID 的取消结果，b 的执行次数为零。进程测试需独立观察父、子进程结束及管道关闭，不能只检查 CLI 的退出码。

## 下一轮学习入口

- 接入网络前：阅读 Java `llm/OpenAICompatProvider.java` 与 [SSE 规范](https://html.spec.whatwg.org/multipage/server-sent-events.html#event-stream-interpretation)，整理 UTF-8 跨块、空行、多个调用交错和异常 EOF 的输入样本。
- 开放文件前：阅读 Java `tool/PathSafety.java` 及其测试，整理 Windows 路径、链接、目录边界和读量限制。验证前只用内存假工具。
- 每次只选一个问题记录：原行为、证据、Rust 选项、取舍、反例、对应验收编号。标明阅读结论与实测结果的区别。

后续阶段的学习地图与语言点索引见 [19 · 源码导读](19-source-guide.md)。
