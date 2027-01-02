# 27 · 只读同步子代理（L6 · `0.2.6`）

日期：2026-12-30 · 版本：`0.2.6` · 平台：Windows x86_64 MSVC · 来源：[21 · 第 5 轮 D5.1](21-harness-5-rounds.md)

> 后续变更：`0.2.16` 起子代理内部请求的 token 与缺失计数计入父 `/usage` 与持久化 Pair（见 [37 · 子代理用量](37-subagent-usage.md)）；`0.3.47` 起 `Subagent` 规则支持 `ask`：命中时在子代理启动前打印有界 prompt 预览并要求六位确认，批准后才启动子代理，默认 `--allow-subagent`（`Allow`）仍不询问（见 [88 · Subagent 规则的 ask 审批](88-subagent-ask-rules.md)）；`0.3.52` 起 `Subagent` 支持可选 `description` 短标签（1 到 120 个 Unicode 字符、无控制字符），只在需要确认的审批预览中显示，不参与规则匹配、审批标签或子代理上下文（见 [93 · 子代理可选 description 标签](93-subagent-description.md)）；`0.3.57` 起子注册表继承父会话已加载的 `RCC.md` 项目偏好，子请求开头带同一份 `Project preferences from RCC.md` 用户消息，父未加载或 `RCC_NO_RCC=1` 时仍只有 `prompt`（见 [98 · 子代理继承 RCC.md 项目偏好](98-subagent-project-preferences.md)）；本文保留 `0.2.6` 只读同步子代理 v0 快照。

## 1. 范围与开关

新增可选工具 **`Subagent`**，默认不暴露；只有显式传入 `--allow-subagent` 才在可用工具列表中出现。

- 前置条件：父会话必须是只读文件授权模式，即 `--root DIR` 加上 `--share-project` 或至少一个 `--allow-read FILE`；`--allow-subagent` 与 `--allow-edit`、`--allow-shell` 互斥；不满足时返回用法错误（`-p` exit 2；`chat` 首轮请求前报错）。
- `--allow-subagent` 与 `--trust-rcc`、`--trust-skills`、`--trust-hooks` 独立：不新增任何文件/Shell 权限，只决定是否暴露 `Subagent` 工具；权限内核中映射为 `Kind::Subagent` 的 `Allow`（显式开关即同意该只读子代理使用同一模型端点并发起额外模型调用，无逐次六位确认）。
- `chat` 与 `-p` 共用同一参数解析；`--resume` 与文件授权参数同理，带 `--allow-subagent` 的选项不持久化，`/clear`、成功 `/model` 切换、恢复会话时随 `Scope` 清空。
- 调用约束：`Subagent` 必须**单独提交**（不能与 Read/Edit/Write/Shell/另一个 Subagent 同批）；混批返回 `Submit Subagent alone`。在 `try_run` 中计入 `Kind::side_effecting`，避免在外层最后一轮预算已用尽时再发起子模型调用。

## 2. 工具协议

`tools::parse` 使用严格结构 `SubagentArgs { prompt: String }`（`deny_unknown_fields`）：

| 参数 | 规则 |
|---|---|
| `prompt` | 必填字符串；去首尾空白非空；≤4096 字节；不含 NUL；允许内部换行/普通文本 |

`wire_args` 在 OpenAI/Anthropic 两个协议中统一回写为 `{"prompt":"..."}`；schema 为：

```json
{"type":"function","function":{
  "name":"Subagent",
  "description":"Run a synchronous read-only subagent in a fresh context with the same authorized read-only files. Submit alone; returns a summary of at most 8 KiB.",
  "parameters":{"type":"object","properties":{"prompt":{"type":"string"}},"required":["prompt"],"additionalProperties":false}
}}
```

返回值：`Outcome::Content(<摘要>)` 或 `Outcome::Failed("Subagent failed: ...")` / `Outcome::Cancelled`。

## 3. 子代理上下文与权限

`Registry::readonly_child` 从父权限对象派生只读子注册表：

- `files`：克隆父会话的已授权文件快照（`--allow-read` 的有限文件，或 `--share-project` 的只读项目快照）；不重新扫描磁盘，不能读取父快照之外的文件。
- `project`：沿用父值（决定 `Read` 参数是否带枚举以及 `Glob`/`Grep` 的范围）。
- `policy`：仅当父注册表对 `Read` / `Glob` / `Grep` 的 `decision` 为 `Allow` 时，子注册表才允许对应工具；`Edit` / `Write` / `Shell` / `Subagent` 一律无规则（默认 Deny）。因此 `--share-project` 子代理可见 `Read`/`Glob`/`Grep`，`--allow-read` 子代理只可见 `Read`；不存在写工具、Shell 工具或递归子代理。
- `instructions`（`0.3.57` 起为父 `instructions.clone()`，即同一份 `RCC.md` 项目偏好；此前为 `None`）、`target: None`、`shell: None`、`hooks: Hooks::empty()`、`trace: false`、`read_first: false`、独立 `DenialTracker`；不注入父会话技能索引，不读取父会话 `Pair`/历史，也不运行业务项目的 Hooks（父的 Pre/Post Hook 只看到外层 `Subagent` 调用本身）。
- 子代理使用同一 provider/model/endpoint，内部是独立 `rcc::try_run`：初始 history 只有用户消息 `prompt`，预算固定 **4 轮**；内部只读工具批由子注册表 `batch` 执行（沿用最多 4 路并行读、整批校验、取消标志与拒绝计数）。子请求不输出流式预览，`usage` 传 `None`（不计入父 `/usage` 统计）；不写会话文件，不保存子对话，父会话只记录外层 `Subagent` 工具名与状态（L4 Pair 元数据）。

## 4. 执行、取消与摘要截断

- 入口：`main::ask` 的 execute 闭包在 PreToolUse Hook/权限预检后识别 `Kind::Subagent` 分支，单调用先 `precheck`，再 `readonly_child()` 并调用 `subagent::run`，最后 `finish` 写父拒绝计数。
- 外层 `PreToolUse` Hook 在 `Subagent` 调用前运行，hook input 摘要为 `prompt`；`PostToolUse` 在返回后运行（结果摘要为 `ok`/`failed: ...`）。`Stop` Hook 仍只在外层最终答案处运行；内层 `try_run` 不执行 Stop Hook。
- 取消：子模型请求通过 `tokio::select!` 监听 Ctrl+C（增强终端还会 `Raw::enter`/`editor::cancel()`），取消时置位外层 `stop` 并返回 `Status::Cancelled`，父得到 `Outcome::Cancelled`；子工具批检查同一 `stop` 标志。若在子内存搜索进行中按下取消，会在下一次子模型请求或工具批检查点生效（v0 边界，见 SUBAGENT-01）。
- 结果映射：
  - 子 `Status::Complete` 且最后为 `Message::Answer(text)` → `Outcome::Content(subagent::summary(text))`。
  - 摘要**最多 8 KiB**（按 UTF-8 字节；保留字符边界），超出时截取前缀并在末尾追加 `\n[subagent summary truncated to 8 KiB]`（总长仍 ≤8192 字节）。
  - 子 `Status::Cancelled` → `Outcome::Cancelled`。
  - 其它失败（`Limit` / `ProtocolError` / `RequestFailed` / `Http` / `Timeout` / `ContextFull` / `StreamError` / `OutputLimit`）→ `Outcome::Failed("Subagent failed: <status>")`；父模型收到失败工具结果后可继续自行处理。
- 外层预算：父 `try_run` 的一次工具调用对应子代理一次同步执行；子代理不占用父的剩余轮次数，但父调用 `Subagent` 本身消耗父的一轮，且受 `side_effecting` 最后一轮保护。

## 5. 安全与边界

- 子代理只能访问父会话已经获得授权的只读文件快照；但快照内容可能包含不可信文本，模型可能受提示注入影响——即使如此，子工具集/策略仍只有只读三工具，不能写文件、执行 Shell 或嵌套子代理。`Subagent` 不是 OS 隔离环境，仍与父进程共享内存/模型凭据；每次调用会克隆一份父只读快照（大项目有内存复制成本）。
- 每次 `Subagent` 最多触发 4 次子模型请求；父一轮内模型可多次调用 `Subagent` 但每次独立 4 轮预算，成本按实际请求计。v0 未把子请求 token 汇入父 `/usage`，也不支持流式预览、后台/异步、并发子代理、worktree、模型/工具子集选择、`description` 字段或结构化 JSON 返回。
- 已知边界记入 [SUBAGENT-01](OPEN-ITEMS.md)；Linux/macOS 未实测归 REL-01。

## 6. 测试与验收

- Rust 单测：`src/subagent.rs` 3 项（短摘要不变/精确上限；长 ASCII 摘要截断到 8192 并带提示；中文多字节边界合法）；`tools.rs` 增加 `Subagent` 解析/严格字段/批量守卫；`permissions.rs` 增加默认 Deny、flag 组合校验、`readonly_child` 只读策略与 schema 过滤；`wire_roundtrip` 覆盖 `Subagent`。
- Python 端到端（`tests/subagent.py`，5 项）：父调用 `Subagent` → 子独立上下文读取授权文件并回传摘要（父不接收原文）；长摘要按 8 KiB 截断；默认不暴露 Subagent、非法 flag 组合 exit 2、`--share-project` 子工具为 Read/Glob/Grep（无 Subagent/写工具）；子代理无法递归且内层 4 轮预算耗尽返回 `Subagent failed: Limit`；`chat --allow-subagent` 接受参数并暴露 schema。
- 实测：Rust 60 单测 + 11 离线集成 = 71；Python 164（原 159 + 5 `subagent.py`）；合计 235；LLVM 行覆盖 **91.28%**（4980/5456）；release `rcc 0.2.6` 体积 9.33 MB。

## 7. 改动文件

- 新增 `src/subagent.rs`（`run`、`summary`、常量与单测）、`tests/subagent.py`。
- `src/lib.rs`：`ToolInput::Subagent(String)`、`Kind::Subagent`（`side_effecting` 包含）。
- `src/tools.rs`：注册 7 个工具、`Subagent` schema/解析/`wire_args`、`readonly_child`、`batch` 单调用守卫、测试。
- `src/permissions.rs`：`--allow-subagent` 解析与组合校验、`Kind::Subagent` Allow 规则、拒绝计数键；测试。
- `src/main.rs`：注册 `subagent` 模块、usage 帮助、execute 闭包 Subagent 分支、hook_input 摘要。
- `src/repl.rs`：`chat` 接受 `--allow-subagent` 布尔选项。
- `src/hooks.rs`：`TOOL_NAMES` 增加 `Subagent` 供 matcher 使用。
- 版本：`Cargo.toml` / `Cargo.lock` 的 `rcc` 由 `0.2.5` → `0.2.6`（未改动依赖版本）。
- 文档：`README.md`、`docs/README.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/OPEN-ITEMS.md`、`docs/21-harness-5-rounds.md`、`docs/review/00-index.md`、新增本文件与 [31 · review](review/31-subagent-v0.md)。