# 26 · Hooks v0：PreToolUse / PostToolUse / Stop（L5 · `0.2.5`）

日期：2026-12-30 · 版本：`0.2.5`（后续 `0.2.11` 追加 stdin 事件 JSON 与单 hook `timeout_ms`，见 [32 · Hooks v0.2](32-hooks-stdin-timeout.md)；本文保留 v0 快照） · 平台：Windows x86_64 MSVC · 来源：[21 · 第 4 轮 D4.2](21-harness-5-rounds.md)

> 后续变更（`0.3.51`）：顶层 `total_timeout_ms` 改为同一用户问题内跨 Pre/Post/Stop 与同批多调用共享，并只按 hook 实际运行时长扣减；详见 [92 · 同一问题内共享 hook 总预算](92-shared-hook-budget.md)；`0.3.53` 起一次 hook 命令的 stdout 与 stderr 合并读取上限为 4 MiB，超过返回 `hook output exceeded 4 MiB` 并终止进程树（见 [94 · Shell 合并输出总量上限](94-shell-output-cap.md)）；`0.3.61` 新增第四个事件 `UserPromptSubmit`（模型请求前 fail-closed 放行/拒绝，见 [102 · UserPromptSubmit hook](102-user-prompt-submit-hook.md)）。本文其余内容保留 `0.2.5` v0 快照。

## 1. 范围与开关

Hooks v0 只做项目级三个事件：`PreToolUse`、`PostToolUse`、`Stop`。必须显式传入 `--trust-hooks DIR` 才会读取 `DIR/.rcc/hooks.json`；不传开关时不会扫描任何项目 hooks。

- `rcc -p PROMPT ... --trust-hooks DIR`：随权限参数一起解析，权限 `Registry.hooks` 持有已加载配置。
- `rcc chat --trust-hooks DIR ...`：与 `--trust-skills DIR` 同样是独立信任参数；`/clear`、成功 `/model` 切换、`/resume` 会通过重置 `Scope` 撤销信任；`--resume` 与 `--trust-hooks` 不能同用；重复传 `--trust-hooks` 返回用法错误。
- 加载失败（目录不存在、缺少 `.rcc/hooks.json`、配置超限/非 UTF-8/非法 JSON/未知字段/非法 matcher/空命令等）直接报错退出（exit 2），不会带着半加载配置继续。

## 2. 配置格式与边界

`.rcc/hooks.json`（UTF-8 严格 JSON，≤16 KiB；`.rcc` 目录与文件必须是真实目录/文件，拒绝符号链接/重解析点）：

```json
{
  "PreToolUse": [
    {"matcher": "Shell", "command": "python check.py"}
  ],
  "PostToolUse": [
    {"matcher": "*", "command": "python warn.py"}
  ],
  "Stop": [
    {"command": "python stop-check.py"}
  ]
}
```

- 事件字段：`PreToolUse` / `PostToolUse` / `Stop`，其他字段拒绝（`deny_unknown_fields`）。
- 条目字段：`command` 必填，非空、≤4096 字节、无 NUL；`matcher` 可省略或为 `*`（匹配所有工具），`PreToolUse`/`PostToolUse` 也可精确匹配 `Read` / `Glob` / `Grep` / `Edit` / `Write` / `Shell`；`Stop` 只允许省略或 `*`。
- 上限：每类事件最多 16 条，总计最多 32 条。
- `Hooks::load` 先 `canonicalize` 可信目录，再检查 `.rcc` 与 `.rcc/hooks.json` 的元数据（`files::linked` 与非目录/非文件拒绝），读取时用 `take(16 KiB + 1)` 防止超限文件整读。

## 3. 执行与事件数据

- 复用了 `shell::run` 的有界执行：在可信目录 `DIR` 下前台执行，`HOOK_TIMEOUT_MS = 5_000`，stdout/stderr 各最多保留 32 KiB（`shell::run_with_env` 只是额外注入每个子进程的环境变量）；超时/取消/错误走同一进程树清理。hooks 不弹审批，`--trust-hooks` 的显式信任即授权（无沙箱、当前用户权限、可访问 `DIR` 之外路径）。
- 事件上下文通过环境变量传入，不写 stdin：
  - `RCC_HOOK_EVENT`：`PreToolUse` / `PostToolUse` / `Stop`；
  - `RCC_HOOK_TOOL`：工具名（`Stop` 为空串）；
  - `RCC_HOOK_PAYLOAD`：单行 JSON，字符串字段按字符截断到 1024：
    - Pre：`{"event":"PreToolUse","tool":"Read","input":"<摘要>"}`；`input` 对 `Read`/`Edit`/`Write` 为文件路径，`Glob`/`Grep` 为模式，`Shell` 为命令文本（不含 Edit/Write 正文）；
    - Post：`{"event":"PostToolUse","tool":"Read","outcome":"ok 或 failed: ..."}`；`outcome` 包含工具结果前缀（截断到 1024 字符）；
    - Stop：`{"event":"Stop","answer":"<答案前缀>"}`（截断到 1024 字符）。
- 同事件的匹配条目按 JSON 中顺序串行运行；第一个返回阻断即停止后续条目。

## 4. 输出协议与三类事件语义

stdout 用 JSON 表达决定（`HookOutput`：`decision` / `reason` / `warning`，严格字段）：

| 事件 | 允许 | 阻断 / 失败 | 效果 |
|---|---|---|---|
| `PreToolUse` | exit 0 且 stdout 为空，或 `{"decision":"allow"}` | `{"decision":"block","reason":"..."}`、非零退出、超时、启动/等待失败、输出截断、非法 JSON、缺少/非法 decision | **fail-closed**：整个工具批不执行 |
| `PostToolUse` | exit 0 且空输出、`{}` / `{"decision":"allow"}` | 任意非零退出、超时、截断、非法 JSON 或 `{"warning":"..."}` / `{"reason":"..."}` | 只向 stderr 打印 `Hook warning: PostToolUse hook for <Tool>: ...`，不改变结果 |
| `Stop` | exit 0 且 stdout 为空，或 `{"decision":"allow"}` | 同 Pre 的阻断/失败条件（fail-closed） | 保留原答案并追加 `Message::Meta`，同一 8 轮预算内继续 |

- `PreToolUse`：在 `ask` 的 execute 闭包开头、权限预检/审批/工具执行之前逐调用运行。任一调用被阻断或失败时，**整批**都不执行：被阻断的调用得到 `Outcome::Failed("Hook blocked: <reason>")`，同批其它调用得到 `Outcome::Failed("Hook blocked: batch skipped after another call's PreToolUse hook blocked: <reason>")`。不弹审批、不进入拒绝计数（`DenialTracker` 不变）。非零退出的 reason 为 `exit <code>: <stderr 或 stdout 去空白>`（上限 300 字符）。
- `PostToolUse`：正常执行（未被 Pre 阻断）的批次结束后，对每个调用运行；`eprintln!("Hook warning: ...")`，不修改 `Outcome`；任务取消（`stop` 置位）后跳过。支持 `{"warning":"..."}` 或 `{"reason":"..."}`；非零退出/超时/截断/非法 JSON 也转为告警。工具结果正文仍由原有 Outgoing 截断逻辑控制。
- `Stop`：仅当模型返回非空最终答案且未取消时运行。允许则原流程 `history.push(Message::Answer(answer))` → `Status::Complete`。阻断/失败时，先保留该次 `Message::Answer(answer)`，再追加 `Message::Meta("Stop hook blocked the previous answer: <reason>. Continue working or answer again.")` 并继续循环；预算用尽则 `Status::Limit`（该轮不保存到会话）。`try_run` 的 `stop_hook` 回调由 main 传入；`run` 旧入口传恒允许回调，离线测试不受影响。
- `Message::Meta` 是内部消息：`provider` 编码为 `role=user`、内容前缀 `[rcc-hook] `；`main`/`repl` 只把最终 `Message::Answer` 当作答案输出和保存，`Meta` 不进入会话 `Pair`；`anthropic` 编码对 `role=user` 原样透传，因此双协议均可用。
- 取消：Stop hook 在 `interruptible` 中执行，Ctrl+C/ESC 时置位 `stop` 并终止 hook 子进程，循环在下一轮顶部以 `Status::Cancelled` 结束；Pre/Post hook 在 execute 闭包内同步执行，Ctrl+C 要等当前 hook 批次结束或 5 s 超时生效，子进程仍由 `shell::run_with_env` 的超时/进程树清理约束（HOOK-01）。

## 5. 与权限模型的关系

- Hooks 是**额外的项目事件层**，不替代权限判定内核：文件/Shell 授权仍由 `permissions::Policy` 与 `precheck` 决定；Pre hook 在预检/审批之前运行，可提前阻断（即使该调用本会被权限拒绝或请求审批）。
- 不修改工具输入、不自动批准、不绕过审批；`--trust-hooks` 不提供任何文件或 Shell 权限，`--trust-hooks` 只允许配置的 hook 命令运行（hook 命令本身以用户权限执行，因此信任边界等同于运行项目脚本）。
- 已知边界集中在 [HOOK-01](OPEN-ITEMS.md)：仅三事件、不支持改写输入、异步、自定义超时、stdin JSON；事件 JSON 截断到 1024 字符；`PreToolUse` 失败关闭会连同批内其它只读调用一起跳过；hooks 同步执行（最多 16 条 × 5 s），未做并行/总时长上限；Windows 已实测，Linux/macOS 未验收。

## 6. 测试与验收

- Rust 单测（`src/hooks.rs`，5 项）：配置缺失/非法 JSON/非法 matcher/未知字段拒绝；Pre allow/block/非法 JSON/非零退出/环境变量工具名/fail-closed；Pre 超时（内部 `pre_tool_use_with_timeout` 150 ms）fail-closed；Post 告警与非零退出不阻断；Stop 一次阻断后放行。
- Python 端到端（`tests/hooks.py`，8 项）：Pre 需显式信任且阻断时工具不执行；整批 Pre 阻断全部跳过且不泄露文件内容；`chat --trust-hooks` 路径；Pre 非零退出 fail-closed；Post 仅告警且结果保留；Stop 阻断后第二次请求带 `[rcc-hook]` meta 并完成；无效配置在 `-p` 与 `chat` 均 exit 2；重复 `--trust-hooks` 拒绝。
- 实测：Rust 55 单测 + 11 离线集成 = 66；Python 159（原 151 + 8 `hooks.py`）；合计 225；LLVM 行覆盖 91.17%（4749/5209）；release `rcc 0.2.5` 体积 9.30 MB。

## 7. 改动文件

- 新增 `src/hooks.rs`（配置、校验、执行、决策解析与单测）、`tests/hooks.py`。
- `src/shell.rs`：新增 `run_with_env`，`run` 委托给它，原有调用不变。
- `src/lib.rs`：增加 `Message::Meta`；`try_run` 增加 `stop_hook` 回调，`run` 包装传恒允许。
- `src/provider.rs`：`Message::Meta` 编码为用户消息 `[rcc-hook] ...`。
- `src/permissions.rs` / `src/tools.rs`：解析 `--trust-hooks DIR`，装载到 `Registry.hooks`。
- `src/main.rs`：注册 `hooks` 模块、usage 帮助、execute 闭包 Pre/Post 集成、Stop hook 回调、`hook_input` 摘要。
- `src/repl.rs`：`chat` 参数解析 `--trust-hooks DIR` 启动校验与持久选项（随 `Scope` 清空撤销）。
- 版本：`Cargo.toml` / `Cargo.lock` 的 `rcc` 由 `0.2.4` → `0.2.5`（未改动依赖版本）。
- 文档：`README.md`、`docs/README.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/OPEN-ITEMS.md`、`docs/21-harness-5-rounds.md`、`docs/review/00-index.md`、新增本文件与 [30 · review](review/30-hooks-v0.md)。