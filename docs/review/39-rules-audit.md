# 39 · 权限审计日志复核（PERM-03 续）

日期：2026-12-30 · 版本：`0.2.14` · 基线：`bf9b399`（`0.2.13`） · 平台：Windows x86_64 MSVC

对应需求：[35 · 权限审计日志 v0](../35-rules-audit.md)、[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：新增显式 `--rules-audit FILE`，每次 `Registry::precheck` 追加一行 JSONL，记录 `time_ms/tool/target/base/decision/repeated_denial`；保持默认无审计时行为与性能不变。版本 `0.2.14`。
- **风险 1：审计失败被静默吞掉**：如果写日志失败仍返回原决策，工具可能在审计缺失情况下执行。决策：`precheck` 先写审计，失败返回 `Outcome::Failed("Tool denied: permission audit failed (<原因>)")`；调用方按 Deny 处理，工具不执行。单测把审计文件替换成目录模拟写失败并断言失败闭合。
- **风险 2：启动路径不安全/静默失败**：显式路径若是符号链接、重解析点或目录，应启动拒绝；父目录缺失/不可写应启动拒绝，且不能进入模型请求。决策：`check_audit_path` 先 `symlink_metadata` 检查链接/非普通文件，再以 `create(true).append(true)` 尝试打开；`registry` 与 `repl::start` 都在流程前调用。
- **风险 3：敏感信息泄露到审计文件**：`target` 可能包含命令、prompt、路径或 MCP 参数。决策：`audit_clamp` 只保留前 256 字符并加 `…`；`Mcp` 只记完整工具名不含参数（与 `target_of` 现有口径一致）；不记录审批码、用户输入、工具输出、规则来源或执行结果。
- **风险 4：重复拒绝封锁记录不一致**：连续拒绝封锁时 `decision_call` 可能是 `allow`（规则未变）但实际结果应是 Deny。决策：`precheck` 计算 `repeated = self.denials.blocked(call)`，审计时把 `logged` 置为 `Deny` 并记 `repeated_denial: true`；审计失败同样在封锁/原决策返回前触发。
- **风险 5：子代理/聊天生命周期**：`readonly_child` 若继承审计路径会在子代理内部重复写审计，且父调用已有 `Subagent` 记录。决策：子注册表 `audit: None`；`chat` 的 `--rules-audit` 走 options，`/clear`、成功切模型、`/resume` 清空，`--resume` 不能再带它（非空 options 拒绝）。每条问题重建注册表会再次校验路径。

## 改后复核

- `src/permissions.rs`：`decision_name`(356)、`check_audit_path`(365)（`symlink_metadata` + `files::linked` + `is_file` 后 `OpenOptions::create.append.open`）、`audit_clamp`(379)（字符数上限 256，超限追加 `…`）、`append_audit`(387)（`serde_json::json!` 序列化单行 + `\n`，追加打开失败/写入失败返回静态错误）；`--rules-audit` 解析(484)仅接受一次、重复落入 `USAGE`；`registry` 启动时调用 `check_audit_path` 并把路径存入 `Registry.audit`(621)。
- `src/tools.rs`：`Registry.audit: Option<PathBuf>`(170)；`precheck`(182) 先取 `base`、`decision`、`repeated`，若配置审计路径则调用 `append_audit`（封锁时 `logged = Deny`），失败直接返回 `Failed("Tool denied: permission audit failed (...)")`；正常路径随后按原顺序返回 repeated 封锁或 Deny 拒绝或 `Ok(())`。所有调用方（`batch`/`read_batch`/`main.rs` 的 Shell/MCP/Subagent 分支）走统一 `precheck`，无需额外埋点。
- `src/repl.rs:132`：`chat --rules-audit FILE` 启动时 `check_audit_path` 并写入 options；其余参数解析逻辑不变。
- **测试**：Rust 新增 `rules_audit_logs_precheck_and_fails_closed_on_write_error`（两条记录字段、deny/allow 决策、审计文件变为目录后失败闭合）；Python 新增 `test_rules_audit_logs_decisions_and_rejects_invalid_path`（端到端两行 JSONL、目录路径拒绝、重复 flag 拒绝）。全量 Rust 86（75 单测 + 11 离线集成）+ Python 184 = **270**；`scripts/verify.py` 通过；LLVM 行覆盖 6426/6998 = **91.83%**；Release `rcc 0.2.14` 10,260,992 字节（9.79 MB）。

## 非阻塞观察

1. 每次 precheck 都重新打开审计文件并 `write_all`，未做 `sync_data`/flush 持久化与轮转；性能影响在高并发只读批次下为每调用一次打开+写入，当前规模可接受，文档已说明并发追加未做跨进程锁。
2. 审计记录没有规则命中来源（用户/CLI/项目）或匹配模式，也没有审批结果/执行结果；属于“决策流水”而非完整审计事件。若后续需要可给 `TargetRule` 加来源标签并在 `append_audit` 输出 `rule` 字段。
3. 读工具路径过滤在 `search` 内执行，审计只记调用级目标；没有逐文件隐藏记录，避免审计文件暴露敏感文件名清单（部分）。
4. `--rules-audit` 在 `chat` 中随授权清空，用户若需跨 `/clear` 保留需重新传入；与现有 options 生命周期一致。

## 结论

**通过，可提交。** 权限审计日志 v0 落地且写失败闭合；PERM-03 剩余隐式项目发现、`allow-always`、审批/执行结果与规则来源审计。
