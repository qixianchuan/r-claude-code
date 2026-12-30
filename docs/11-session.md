# R61–80 · 交互会话与上下文预算

## 学习与验收计划

|轮次|阅读依据 → 取舍|验证|
|---|---|---|
|61|Java `Session.java:26–49` 有项目键、元数据和半行恢复|按启动工作目录隔离，尾行截断后可续写|
|62|[Codex recorder](https://github.com/openai/codex/blob/cfbdbdcc4a6308425c91e70d30fca332f1bdd530/codex-rs/rollout/src/recorder.rs) 用 JSONL 记录运行|只追加成功的问答，不重新派发历史工具|
|63|[Goose active_run](https://github.com/block/goose/blob/250d77def390b48065d22aa8841e1404361b69d8/crates/goose/src/agents/active_run.rs) 将运行与会话分开|不持久化权限、取消标记、文件快照|
|64–67|一问一答同一行；随机 ID、时间、版本、目录、模型和服务地址|写锁防止两个进程交错，单会话上限 16 MiB，拒绝损坏中间行|
|68–70|列表显示 ID、轮数、首问摘要，恢复最新或指定 ID|跨目录隔离，拒绝切换服务后静默发送历史|
|71–73|标准库逐行读兼容管道、Windows 和测试，终端显示提示符|末尾反斜杠续行，/history 查看输入，EOF 退出；暂不做方向键编辑|
|74–75|本地斜杠命令先于模型处理|/help /clear /exit /sessions /resume；切换会话清除文件授权|
|76|Chat Completions 可选 usage 帧|区分服务上报与缺失；多请求累计|
|77–78|按 UTF-8 字节粗估，给已完成轮次独立预算|只携带最新连续完整问答；不改磁盘记录；当前问题与工具仍受原有限制|
|79–80|合成问题、临时用户目录、回环服务|跨进程与失败回归，Windows Debug/Release 验收|

边界：普通 `-p` 保持临时；交互默认本地明文保存，`--no-save` 仅在内存保留。`/clear` 开新会话，不删除旧文件。问答可能含私有代码；恢复会把选中的问答发往原服务和模型。恢复不重新执行任何工具。`--root` 只决定本次文件访问，项目标识取进程启动目录。暂不承诺与 Java 日志格式互通。

## R80 复核 · 2026-12-30

Windows x64 MSVC。首轮发现 Windows 独占 JSONL 文件后无法在会话内列出自己；改用同 ID 的 `.lock` 文件持有写锁，进程退出时释放。`test_concurrent_writer` 验证第二进程只可列出，会话退出后可续写。中文预算样本 `two` 与 `蓝色` 共 9 字节，修正预期预算为 11。日志提交以 LF 结尾为准；末尾残行在打开续写时移除，中间坏行拒绝并保留文件。列表跳过不可读或无完整问答的日志。

新增 `tests/session.py` 11 项，包括跨进程、目录隔离、错误轮次、历史裁剪、恢复无权限、多行、usage 缺失及锁竞争。`cargo fmt --check`、严格 Clippy、Rust 8 项通过；`python -m unittest discover -s tests -p '*.py' -q` 默认及 `RCC_TEST_RELEASE=1` 各 53 项通过，合计 61 个独立测试。Release 5,747,712 字节。使用临时用户目录与回环 HTTP 模型；未验证真实服务、Linux/macOS 或交互方向键。当前列表会读取并解析每个候选日志，数量较多时可考虑单独索引。服务端用量只累计已完成并成功提交的问答，不作账单依据。
