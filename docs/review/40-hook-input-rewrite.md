# 40 · PreToolUse 输入改写复核（HOOK-02）

日期：2026-12-30 · 版本：`0.2.15` · 基线：`0e2fc37`（`0.2.14`） · 平台：Windows x86_64 MSVC

对应需求：[36 · Hooks v0.3：PreToolUse 输入改写](../36-hook-input-rewrite.md)、[OPEN-ITEMS · HOOK-02](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：为 `PreToolUse` 的 allow 输出增加可选 `updated_input`，改写同一工具的参数；改写后重新走 `tools::parse`、权限 `precheck`、审批与执行；`PostToolUse`/`Stop` 不生效。版本 `0.2.15`。
- **风险 1：hook 改写绕过授权/审计**：如果直接用改写参数执行而跳过或沿用旧参数的权限检查，会绕过文件授权或使审计记录错误。决策：改写发生在 `precheck`/审批前，后续全部走 `effective` 调用：`effective[index].input = parsed`，因此权限规则、`--rules-audit`、拒绝计数、审批预览、执行、Post hooks 与结果事件都针对改写后的调用；无法通过 hook 增加授权。
- **风险 2：非法参数进入执行**：hook 可能输出非对象、字段错误、超长字符串或改变结构。决策：用原工具名（MCP 用原完整工具名）调用 `tools::parse` 重新解析；任何 `None` 把整批标记 `blocked = Some((index, "invalid updated_input"))`，沿用既有 `Hook blocked:` / `batch skipped` 文案，不进入权限/执行，也不计入拒绝计数。
- **风险 3：改写切换工具类型或传入恶意 MCP 工具名**：`updated_input` 只是该工具参数对象，解析时使用原 `call.kind().name()` / 原 MCP full name，而不是 `updated_input` 中的 name；工具类型与 ID 不变。
- **风险 4：`Call` 不可克隆导致批次改写困难**：给 `Call` 与 `ToolInput` 增加 `Clone` 派生，复制批次为 `effective: Vec<Call>`，保留所有原始调用对齐（结果仍与原始 `calls` 长度/顺序一一对应）；`try_run` 原始历史结构不变。
- **风险 5：`updated_input` 被 Post/Stop 误用**：`decision_outcome` 返回 `Option<Value>`，`Stop` 显式 `let _ = decision_outcome(&output)?;` 忽略改写值；`PostToolUse` 只读取 warning/reason 路径，不处理 `updated_input`；文档明确仅 PreToolUse 生效。多个 Pre hook 采用 last-wins，已写入边界。

## 改后复核

- `src/hooks.rs`：`HookOutput` 新增 `#[serde(default)] updated_input: Option<serde_json::Value>`（`:66`）；`pre_tool_use`/`pre_tool_use_with_timeout`（`:167` 起）返回 `Result<Option<Value>, String>`，循环内逐个 `decision_outcome`，`Some(value)` 覆盖 `updated`（last-wins）；`decision_outcome`（`:354`）取代旧 `decision_block`：非零退出/超时/启动失败/输出截断仍返回 Err，stdout 空返回 Ok(None)，allow 返回 `updated_input`，block 返回 reason，非法 decision/JSON 返回 Err。`Stop` 调用 `decision_outcome(&output)?` 并丢弃 Value。
- `src/main.rs`（223–252）：先 `calls.to_vec()` 生成 `effective`；Pre hooks 收集 `rewrites: Vec<(usize, Value)>`；无 block 时逐个 `tools::parse`（`Mcp` 用 `name`，其它用 `original.kind().name()`）并校验 `Some(input)`，失败置 `blocked` 为 `invalid updated_input`；此后 `let calls: &[Call] = &effective;`，所有原有分支、结果对齐、`PostToolUse` 与 `events.tool` 使用 effective；返回 `results` 长度与原始 `calls` 一致。
- `src/lib.rs`：`Call`、`ToolInput` 增加 `Clone` 派生（两者内部类型均已 `Clone`），无公共 API 语义变化。
- **测试**：Rust `pre_rewrite_returns_updated_input`（hook 输出 updated_input 对象，`pre_tool_use` 返回 `Some`）；Python 新增有效改写（Read a→b 返回 BBB、不含 AAA）与非法 updated_input（`file_path` 为整数 → `Hook blocked: invalid updated_input`、不泄露 a.txt）。全量 Rust 87（76 单测 + 11 离线集成）+ Python 186 = **273**；`scripts/verify.py` 通过；LLVM 行覆盖 6468/7041 = **91.86%**；Release `rcc 0.2.15` 10,278,400 字节（9.80 MB）。

## 非阻塞观察

1. 多 hook 改写 last-wins，后续 hook 的事件输入仍是原始 `input`，不会看到前一 hook 的改写；没有冲突拒绝开关。若需要可演进为链式事件/冲突报错，但当前文档明确。
2. 改写不改变模型历史里的原始调用参数，只改变执行结果；对模型而言可能出现“调用参数 A 却得到 B 的结果”，这是 hook 改写的固有语义，依赖受信任 hook 正确使用。
3. 改写后 `Edit`/`Write` 的目标路径若变化，`Registry::modify` 的目标校验通常会报错（`target` 固定授权单文件）；不会自动授权新路径，符合安全边界。
4. `Subagent` prompt 改写会影响子代理输入，但子注册表不继承 Pre hooks（既有设计），外层 hook 只跑一次；无新变化。

## 结论

**通过，可提交。** HOOK-02 的 PreToolUse 输入改写落地并保持授权后置与失败闭合；剩余异步 hooks、额外事件、总预算与多改写合并策略继续挂 HOOK-02。
