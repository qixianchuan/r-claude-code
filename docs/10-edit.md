# R41–60 · 经确认的单文件修改

## 调研和选择

|轮次|依据|取舍与验证计划|
|---|---|---|
|41|Java `EditToolTest.java:48–203` 测先读、过期、唯一、replace_all、字面量和恢复|模型须先 Read；按字节复核，测试 `$`、反斜杠和重叠匹配|
|42|[Aider v0.86.1](https://github.com/Aider-AI/aider/blob/v0.86.1/aider/coders/editblock_coder.py) 的 do_replace 处理包装和近似块|Rust 只在指定路径精确匹配，匹配失败要求重读|
|43|[Codex](https://github.com/openai/codex/blob/cfbdbdcc4a6308425c91e70d30fca332f1bdd530/codex-rs/apply-patch/src/lib.rs) 分开 ApplyPatchAction 与统一差异|计划保存修改前后内容，确认后提交同一份计划|
|44|[tempfile persist](https://docs.rs/tempfile/latest/tempfile/struct.NamedTempFile.html#method.persist) 区分替换和禁止覆盖|同目录临时文件、sync_all、保留普通权限位；新文件不覆盖|
|45|UTF-8 BOM、LF 和 CRLF 影响字节|现有文件保留 BOM 和统一行尾；混合换行拒绝|
|46–47|重叠命中也会产生歧义|默认唯一，显式全替换按从左到右非重叠规则；限制结果 64 KiB|
|48–49|Read 单字符串无法表达编辑|Edit(file_path,old_string,new_string,replace_all?)、Write(file_path,content)，严格校验；Write 仅新建|
|50–52|[similar TextDiff](https://docs.rs/similar/2.7.0/similar/struct.TextDiff.html) 支持按行比较和 unified_diff|本地默认预览，展示完整差异，拒绝空改动；纯预览不写文件|
|53–54|确认等待期间文件可能被修改|新鲜确认码逐项批准；拒绝、EOF、外部修改都不写入|
|55–56|进程重启后仍需原字节|项目外用户目录保存前后镜像；恢复要求原根、原路径、当前字节匹配，单独确认；新建回退会删除该文件|
|57–58|模型批次可能并行|写工具只允许单调用轮，禁止项目共享和写授权混用，授权精确匹配；成功刷新快照|
|59–60|实际服务不可重复|临时目录、回环服务、Debug/Release 验证拒绝、冲突、批准、后续读取和跨进程恢复|

约束：只接受稳定可信目录，父目录必须存在。最终校验与操作间仍有并发窗口；不保证断电事务、ACL/扩展属性/硬链接关系或多文件事务。检查点为本地明文，需保护并按需清理。真实项目与模型账号不参与测试。

> 后续变更：`0.3.9` 将检查点从最终名直接写入改为 `.rcc-stage-*` staging + `persist_noclobber` 原子发布，并在 `commit.lock` 内清理强杀遗留 staging、Unix 同步目录项；见 [50 · 状态目录检查点原子发布与中断恢复](50-state-checkpoint-durability.md)。

## R60 结果 · 2026-12-30

Windows x64 MSVC，Rust 1.101.0，Python 3.12。`cargo fmt --check`、严格 Clippy、`cargo test --locked --offline` 8 项通过。`python -m unittest discover -s tests -p '*.py' -q` 在 Debug 和 `RCC_TEST_RELEASE=1` 各通过 42 项（网络 19、搜索 6、编辑 17）。共 50 项独立测试。Release `0.1.0-rc.3` 为 5,663,744 字节。

`tests/edit.py` 用临时用户目录隔离检查点。覆盖 BOM/CRLF 恢复、替换字面量、重叠命中、EOF 与明确拒绝、审批间冲突、检查点失败、Junction、恢复身份和跨进程字节比对。回环模拟服务验证模型先读后改、写入后刷新、单独派发、拒绝越权目标及项目只读限制。真实服务、其他系统、断电和竞争条件未验收。审批读 stdin 为同步操作，直接回车拒绝；网络等待的 Ctrl+C 行为不延伸到审批阶段。
