# 36 · Hooks v0.3：PreToolUse 输入改写（HOOK-02）

日期：2026-12-30 · 版本：`0.2.15` · 平台：Windows x86_64 MSVC（实测）

> 后续变更：`0.2.17` 增加顶层可选链总预算 `total_timeout_ms`，见 [38 · Hooks 链总时长预算](38-hook-total-timeout.md)；`0.3.56` 起多个匹配的 `PreToolUse` 改写逐步用 `tools::parse` 校验并链式传递规范化输入，见 [97 · PreToolUse 改写链的输入衔接](97-chained-hook-input.md)；本文保留 `0.2.15` 输入改写快照。

对应 [32 · Hooks v0.2](32-hooks-stdin-timeout.md) 的后续：在 `PreToolUse` 的 `allow` 输出中新增可选 `updated_input`，允许受信任 hook 在执行前改写**同一工具**的参数；改写结果必须通过工具参数解析器，否则整批失败闭合。`PostToolUse` / `Stop` 中的 `updated_input` 会被 serde 接受但不生效。

## 协议

`PreToolUse` hook 仍按原输出协议返回 JSON；当 `decision` 为 `"allow"` 且包含 `updated_input` 对象时：

```json
{"decision":"allow","updated_input":{"file_path":"b.txt"}}
```

- `updated_input` 是**该工具的参数对象**（与原工具 schema 参数同结构），不是工具名；hook 不能通过改写切换工具类型，`tools::parse(原工具名, 序列化参数)` 必须接受。
- 对 `Mcp` 调用，`updated_input` 是 MCP 工具的 arguments 对象，使用原完整工具名 `mcp__server__tool` 重新解析；不能换工具。
- 多个匹配的 `PreToolUse` hook 依次执行；任一 block/失败立即失败闭合；多个 rewrite 时**最后一个生效**。每个 hook 的 stdin/环境变量事件仍携带批次开始时的原始 `input`，不链式更新后续 hook 的事件输入。
- `updated_input` 解析失败（非对象、缺字段、类型错误、超长/非法字符、MCP 非 JSON 对象等）时：该调用及同批其它调用都不执行，结果分别为 `Hook blocked: invalid updated_input` 与既有 `Hook blocked: batch skipped ...` 文案；不进入权限检查，也不计入连续拒绝计数。
- `PostToolUse` / `Stop` 的 `updated_input` 字段被忽略（仅 `PreToolUse` 生效）；`block` 输出即使附带 `updated_input` 仍只阻断。
- 原 `pre_tool_use` 返回值从 `Result<(), String>` 扩展为 `Result<Option<serde_json::Value>, String>`（`None` 无改写、`Some` 改写参数）；既有调用 `is_ok` / `unwrap_err` 语义保持不变。

## 权限与执行顺序

1. `main::ask` 的工具执行闭包先对原始 `calls` 逐个运行 `PreToolUse` hook，并收集 `updated_input`。
2. 若有有效改写，复制批次为 `effective: Vec<Call>`，用 `tools::parse` 重新解析并替换对应 `input`；`call.id` 保留不变。
3. 后续的 `precheck`（权限规则、拒绝计数、审计）、单调用批约束、审批预览、执行、`PostToolUse` 观察与 `events.tool` 结果都基于改写后的 `effective` 调用。
4. 因此改写**不能绕过授权**：hook 把 `Read a.txt` 改成 `Read b.txt` 后，仍要满足 `b.txt` 的读授权与所有权限规则；权限拒绝/审计记录也针对 `b.txt`。对 `Write`/`Edit` 改写为未授权目标会在审批/目标检查处失败。
5. 模型看到的仍是自己原始发出的工具调用参数；返回给模型的工具结果是改写后调用实际产生的结果（`try_run` 历史结构不变）。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/hooks.rs` | `HookOutput.updated_input`；`pre_tool_use` 返回 `Option<Value>`；`decision_outcome` 统一解析 allow/block/updated_input；Stop 忽略改写值 | 字段(66)、`pre_tool_use`(167)、`decision_outcome`(354) |
| `src/main.rs` | 收集 rewrites、复制 `effective` 批次、按原工具解析并替换；失败按 `invalid updated_input` 阻断全批；执行链路改用 effective | 223–252 |
| `src/lib.rs` | `Call` 与 `ToolInput` 增加 `Clone` 以支持批次复制 | `Call`、`ToolInput` derive |

## 测试与验收

- Rust 新增 `pre_rewrite_returns_updated_input`：`PreToolUse` 脚本输出 `{"decision":"allow","updated_input":{"file_path":"b.txt"}}`，`pre_tool_use("Read","a.txt",…)` 返回 `Some(json!({"file_path":"b.txt"}))`。
- Python `tests/hooks.py` 新增 2 项：
  - `test_pre_updated_input_rewrites_read_target`：模型请求 `Read a.txt`，hook 改为 `b.txt`，最终工具结果返回 `b.txt` 的内容 `BBB`，请求历史中不含 `AAA`。
  - `test_pre_invalid_updated_input_fails_closed`：`updated_input` 中 `file_path` 为数字，结果 `Hook blocked: invalid updated_input` 且不读取 `a.txt` 内容。
- 全量：Rust **87**（76 单测 + 11 离线集成）+ Python **186** = **273** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 186 项 Python）。
- LLVM 行覆盖 **6468/7041 = 91.86%**（门限 85%）。
- Release `rcc 0.2.15`，10,278,400 字节（9.80 MB）。

## 已知边界（HOOK-02 剩余）

- 不支持异步 hooks、额外事件（会话开始/结束等）、自定义总预算、UI 开关，也不支持一个 hook 改写多个调用或跨工具改写。
- 多个 `PreToolUse` hook 的改写为 last-wins，后执行 hook 看的是原始事件输入而非前一个 hook 的改写结果；无冲突合并/拒绝诊断。
- 改写在权限与审计之前生效，模型历史保留原始参数；结果与原始参数可能不一致，依赖 hook 负责保持语义。
- `PostToolUse`/`Stop` 的 `updated_input` 被静默忽略；无 schema 级 `updated_input` 校验提示。
- stdin 事件字段仍限 3800 字符、环境变量 payload 1024 字符；Pre/Post 同步执行，Unix 未实测（REL-01）。
