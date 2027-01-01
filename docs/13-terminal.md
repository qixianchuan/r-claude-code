# R101–120 · 内联终端与流式输出

## 先研究，再选交互边界

|工作项|参考与决定|验收|
|---|---|---|
|101–102|[Codex app](https://github.com/openai/codex/blob/cfbdbdcc4a6308425c91e70d30fca332f1bdd530/codex-rs/tui/src/app.rs) 区分按下与释放；Java `Keys.java` 区分 ESC 与光标序列、`Layout.java` 处理 ANSI 宽度|按键释放无副作用；只测量净化后的用户内容|
|103–104|[Ratatui Terminal](https://docs.rs/ratatui/latest/ratatui/struct.Terminal.html) 支持内联和备用屏；[Crossterm](https://docs.rs/crossterm/latest/crossterm/event/) 提供事件。保留原生滚动历史，用 Crossterm 仅在输入和请求期间接管键盘|正常、错误、取消均释放 raw mode；审批独立读取|
|105–106|字节位置与列宽不同；组合字符不能拆开|用字素簇移动、按显示宽度截取。TTY 才增强，`--plain` 和管道降级|
|107–110|输入需可修改、找回草稿、容纳粘贴|左右、Home/End、退格、Delete、上下历史、反斜杠续行、括号粘贴、Tab 补全|
|111–112|SSE 完整事件后发出文本，不发参数|实时刷新、不重复打印；中断草稿不落盘；管道默认等完整结果|
|113–114|Markdown 跨事件断开|跨段跟踪围栏，标题和代码基本词法高亮；无颜色时保持正文|
|115–117|状态与答案分离|工具状态和 Diff 写 stderr，显示模型、权限和服务上报的累计用量|
|118–120|取消覆盖等待首帧和后续网络等待|模拟中断、伪终端冒烟、旧 CLI 回归、候选 ZIP 复核|

暂不进入备用屏；不显示未经验证的百分比。实时文本在协议完成前属于预览，可能含工具轮的说明；只把成功的最终答案写入会话。权限与批准仍遵循 R41–60。

## R120 实测 · Windows x64 MSVC，0.2.0-dev.1

`python scripts/verify.py` 通过格式、严格 Clippy、20 个 Rust 测试和 60 个 Python 测试（Debug 和 Release 各一次），共 80 个独立用例。另用 `pywinpty 3.1.2` 运行 `python scripts/pty_smoke.py`，设 `RCC_TEST_RELEASE=1` 复测 release。模拟服务首段发出后等待测试驱动看到正文才继续；确认非重复输出、ESC 打断、取消后可用、Tab 补全、向上历史和 F2 多行输入。MSVC 发布目标 EXE 5,897,728 字节。未重新统计 LLVM 覆盖率。

`editor.rs` 按事件移动并裁剪到单行窗口，64 KiB 输入上限；Windows 使用 F2 显式切换粘贴模式，不依赖按键时间猜测粘贴。其他平台请求括号粘贴，尚未实机验证。网络等待时除取消键外的提前输入会被丢弃。Raw 守卫按输入或单次请求作用域释放；进程强制终止无法保证恢复。`terminal.rs` 只识别行首标题、三反引号和少量关键字。复杂 Markdown、主题、全屏布局、输入法候选窗口及不同终端显示差异未验收。管道和 `-p` 保持完整校验后输出；`--plain` 关闭增强输入和流式预览，`NO_COLOR` 控制颜色。尚未连接真实供应商。

> 后续变更（`0.3.48`）：F2 粘贴模式进入时快照草稿；任一插入使 UTF-8 总字节超过 65536 时整笔恢复到进入 F2 前的草稿并忽略后续插入，直到 Enter 清掉溢出提示；非 F2 括号粘贴保持原子拒绝并保留草稿。详见 [89 F2 粘贴模式超限整笔回滚](89-f2-paste-overflow.md)。
