# 24 · 第三批验收与变异结果

`cargo-mutants 27.1.0`，限定 `--bin=rcc`，只在临时副本内执行。基线 `e0a16f0` 与补强版选择相同八处条件，均通过未变异基线；无编译失败和超时。第一轮退出码 1 是发现遗漏的预期结果。两轮均不含 Python 和 `tests/offline.rs`，也不能外推整个工程的变异得分。

|文件|变异|原生单测捕获（前 → 后）|
|---|---|---|
|context.rs|编辑模式比较反转、`>` 改 `>=`|1/2 → 2/2|
|session.rs|元数据条件 `||` 改 `&&`、删除尾行判断取反|0/2 → 2/2|
|stream.rs|响应上限等号、拒答累计从按位或改为按位与|0/2 → 2/2|
|edit.rs|删除 replace_all 取反、增长上限等号|0/2 → 2/2|

复现：从有完整历史的 Git 仓库执行 `python scripts/review_mutants.py baseline`、`python scripts/review_mutants.py current`。需确保 git、cargo 和 cargo-mutants 在 PATH，已缓存依赖。两次串行执行，输出在 `target/review-mutants-{baseline,current}`。选择器依赖源码行号，改动文件后先核对 selection.txt 和选择数量。

基线还复现了 CR-013/014/015 三项行为，修复后重新验证。最终 `scripts/verify.py` 检查格式、严格 Clippy，35 个原生单测、10 个离线集成测试，另有 Python 编辑 27、网络 39、协议 15、搜索 6、会话 28、技能 14，共 129，独立常规测试共 174。Windows Debug、Release、显式 MSVC x64 Release 的 Python 套件均通过；ConPTY 另跑。LLVM 含交互插桩和 src 内联测试：行 3296/3529（93.40%）、函数 95.43%、区域 89.75%，无分支数据，85% 行门禁通过。

开发包从 Git 跟踪清单选择文档、源码、脚本、测试与技能示例，避免收录临时脚本。需在 Git 工作区运行 `scripts/package.py`，打包时仍取磁盘内容，先检查工作区。Windows x64 EXE 为 6,232,576 字节。真实模型、其他系统、远端 CI、签名与许可未验收。
