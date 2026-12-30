# 23 · 单进程多轮资源采样

`scripts/soak.py` 使用 Python、psutil 和隔离用户目录，启动一个 `chat --no-save` 发布程序，历史预算 256，估算窗口 4096。回环 HTTP/1.1 服务按顺序验证每个问题，返回固定 SSE，检测历史消息数不会随轮次无限增加。测试结束需正常退出、无会话落盘。

Windows x64 MSVC `0.2.0-dev.8`：1,000 个问题，1,000 次请求，1 条 TCP 连接，约 0.83 秒。第 10、100、250、500、750、1000 轮采样的工作集依次为 8.07、8.13、8.15、8.19、8.33、8.36 MiB，各点均 93 个句柄、5 个线程。内存模式仍保留输入和答案，工作集有所上升。该样本只覆盖密集短问答，不能推断无泄漏、长时间空闲重连或真实模型延迟。

复现：安装 psutil，运行 `cargo build --release --locked` 后执行 `python scripts/soak.py`。显式 MSVC 目标可先设置 `$env:CARGO_TARGET_DIR='target/x86_64-pc-windows-msvc'`。
