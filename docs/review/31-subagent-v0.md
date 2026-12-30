# 31 · 只读同步子代理复核（`0.2.6`）

日期：2026-12-30 · 基线：`1342ea6`（`0.2.5`） · 目标：`0.2.6` · 对应需求：[27 · 子代理 v0](../27-subagent-v0.md)、[21 · 第 5 轮 D5.1](../21-harness-5-rounds.md)

## 改前 review（设计与风险清单）

1. **默认关闭与最小授权**：`Subagent` 不进入默认工具表；必须 `--allow-subagent` 显式开启，且只允许与只读文件授权组合（`--root` + `--share-project` 或 `--allow-read`）；与 `--allow-edit` / `--allow-shell` 互斥，避免“父有写权限但子只读”的混淆和额外权限面。
2. **只读子权限推导**：子注册表不能重新扫描项目或从选项重建策略；必须由父 `Registry::readonly_child` 克隆同一 `files` 快照、`project` 标记和父 `Allow` 的读工具子集，Edit/Write/Shell/Subagent 全部默认 Deny；无 instructions/target/shell/hooks/persistence。
3. **独立上下文与预算**：D5.1 要求同步只读子代理复用 `try_run` 的预算/校验/取消；实现为内层 `try_run(prompt, 4, ...)`，初始 history 只有 `prompt`，不附带父对话、不写父会话；`message` 工具调用仍整批校验、只有读工具可执行；内层最多 4 轮。
4. **协议与工具表扩展**：新增 `Kind::Subagent` / `ToolInput::Subagent(String)` 会触及 `lib.rs`、`tools.rs` 的 `REGISTRY`/`parse`/`schemas`/`wire_args`/`batch`、`permissions.rs` 的 `DenialTracker::key`、`main.rs` 的 hook input、`hooks.rs` 的 matcher 名单；逐处检查避免遗漏或让子代理暴露写/Shell/递归。
5. **单调用与最后一轮**：`Subagent` 会发起额外模型请求（外部副作用/成本），应单独提交并在 `side_effecting` 中，避免最后一轮预算耗尽后继续调用；混批统一返回 `Submit Subagent alone`。
6. **结果上限与失败映射**：回传摘要必须 ≤8 KiB 且 UTF-8 字符边界安全；截断需带明显标记；内层 Limit/ProtocolError/HTTP/超时/Cancel 要映射为父工具结果，父循环可继续处理。
7. **取消与 Hook 交互**：内层模型请求监听 Ctrl+C/增强终端 ESC；子只读批共享 `stop`；外层 `PreToolUse`/`PostToolUse` 看到 `Subagent` 调用，内层 Read 不重复触发项目 hooks；`Stop` 只在外层最终答案运行。
8. **测试**：Rust 覆盖摘要边界、parse/schema、权限组合与子注册表；Python 覆盖端到端独立上下文、授权快照、8 KiB、默认关闭/非法组合、共享项目子工具集、不可递归与预算耗尽、chat 参数。

## 改后 review（发现与修复）

1. **解析结构误用（实现期发现并修复）**：初版 `parse` 的 `Kind::Subagent` 误复用 `ReadArgs { file_path }`；在编译前检查发现，改为独立 `SubagentArgs { prompt }`，并补严格字段/长度/空白/ NUL 单测。无遗留。
2. **Python 测试索引错误（已修复，非产品缺陷）**：`test_flag_default_deny_validation_and_share_project_child_tools` 原先读取 `requests[-3]`（父请求）验证子工具集；改为 `requests[-2]` 后断言子请求只含 `Read/Glob/Grep`。
3. **逐项复核通过**：
   - `readonly_child`：父 `--allow-read` → 子仅 `Read`；父 `--share-project` → 子仅 `Read/Glob/Grep`；`Subagent`/`Edit`/`Write`/`Shell` 在子策略中均 Deny；无 `instructions`、无 `target`/`shell`、无 hooks，子 `Files` 是父快照克隆。
   - `batch` 对 `Subagent` 先校验单调用与 `precheck`；子代理收到模型发出的递归 `Subagent` 调用时由子策略 Deny，预算 4 轮耗尽返回 `Subagent failed: Limit`。
   - `run_subagent` 的摘要截断按字节边界并保留 `\n[subagent summary truncated to 8 KiB]`，总长 ≤8192；短摘要与多字节测试通过。
   - 内层 `try_run` 的 `execute` 仅调用子注册表 `batch`；内层 `Stop` hook 恒允许；父 `Stop`/Hooks 逻辑未改变。
   - 外层 `Subagent` 前置 `precheck`/后置 `finish` 与既有工具结果处理一致；`Kind::Subagent` 加入 `side_effecting` 后最后一轮不会派发。
   - `--allow-subagent` 组合校验在 `permissions::registry` 中执行（无 root/无读模式/配 edit/shell 均报错）；`chat` 参数已接入且 `Scope` 重置会清空。
4. **剩余非阻塞边界（写入 [SUBAGENT-01](../OPEN-ITEMS.md) 与 [27](../27-subagent-v0.md)）**：
   - 每次 `Subagent` 克隆一份只读文件快照（内存复制，大项目有成本）。
   - 子请求不更新父 `/usage` token 累计、无流式预览；固定 4 轮预算；不支持后台/并发/worktree、模型或工具子集选择、结构化返回/`description` 字段。
   - 子请求不注入父 `RCC.md`，不运行项目 Hooks；子工具执行中取消会在下一检查点/模型请求生效。
   - 子代理是工具级只读约束而非 OS/进程隔离，仍共享父进程内存与模型凭据；Windows 已实测，Linux/macOS 归 REL-01。

## 验证记录

| 项目 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --offline --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --offline --locked` | Rust 60 单测 + 11 离线集成 = 71 通过 |
| Python | 164 项通过（原 159 + `tests/subagent.py` 5 项）；`scripts/verify.py` Debug 164 + Release 164 通过 |
| 覆盖率 | LLVM 行覆盖 4980/5456 = 91.28%（`scripts/coverage.py` gate 85% 通过） |
| Release | `rcc --version` = `0.2.6`；体积 9.33 MB |
| 兼容性 | 既有 225 项测试全部通过；`--allow-subagent` 默认关闭时工具表/行为不变 |

**结论**：无阻塞问题，可以提交推送。后续异步/隔离/用量统计等留待 SUBAGENT-01 或下一阶段。