# 28 · MCP stdio 与动态工具（L7 · `0.2.7`）

日期：2026-12-30 · 版本：`0.2.7` · 平台：Windows x86_64 MSVC · 来源：[21 · 第 5 轮 D5.2](21-harness-5-rounds.md)

## 1. 范围

本批把 MCP 从“仅 CLI 内存演示”推进到 **真实 stdio 子进程 + Agent 动态工具**：

- `rcc mcp --config FILE ...`：保留 `memory` 传输，并新增 `stdio` 传输（`status` / `list` / `schema` / `call` 同样可用）。
- Agent 入口：新增显式开关 `--mcp-config FILE`（`-p` 与 `chat` 均可），读取仅含 `stdio` 服务器的配置；启动时连接每个服务器、完成 `discover`（2026-07-28）或 `initialize`（2025-11-25）生命周期、拉取并校验 `tools/list`，把工具动态注册为 `mcp__<server>__<tool>`，追加到模型的工具 schema 列表。
- 每次 MCP 工具调用都走六位确认码审批（`Kind::Mcp` → `Decision::Ask`）、结果上限 **16 KiB**、按配置 `timeout_ms` 超时并在超时/取消时通过 rmcp cancel-on-drop 向远端发送 `notifications/cancelled`。
- 关闭 MCP-01 中 stdio 范围内的事项；HTTP/SSE、连接复用等剩余扩展面转入 [MCP-02](OPEN-ITEMS.md)。

## 2. 配置格式与校验

配置为严格 JSON（≤16 KiB，未知字段拒绝），顶层字段不变：

```json
{
  "servers": [
    {
      "name": "demo",
      "mode": "discover",
      "transport": "stdio",
      "command": "python",
      "args": ["server.py", "arg1"],
      "cwd": "."
    }
  ],
  "timeout_ms": 2000
}
```

- `servers` 1–8 个，`name` 规则不变（1–24 位小写字母/数字/`-`，不首尾连字符），全局唯一；`timeout_ms` 10..30000。
- `mode`：`discover`（2026-07-28）或 `initialize`（2025-11-25），与原来一致。
- `transport: "memory"`：保持原行为；只允许 `delay_ms`（0..30000），禁止 `command` / `args` / `cwd`。
- `transport: "stdio"`：`command` 必填（非空、≤4096 字节、无 NUL/控制字符）；`args` 0–32 个，每项 ≤4096 字节且无 NUL；`cwd` 可选（非空、≤4096 字节、无 NUL/控制字符，在 `command` 的当前目录解析）；`delay_ms` 必须为 0。
- 其他 transport 一律拒绝。示例默认 `examples/mcp-memory.json` 仍可被 `rcc mcp` 使用。
- Agent 的 `--mcp-config FILE` 要求所有服务器为 `stdio`；配置含 `memory` 服务器返回配置错误（CLI exit 2 / `-p` exit 2），避免把内存 mock 工具带进真实工具表。`--config` 对 `rcc mcp` 仍按显式路径加载；Agent 不接受默认配置，必须显式传路径。
- 工具列表校验（`list_tools`）：最多 64 个、名字唯一且满足 `valid`、`inputSchema.type == "object"`、单个 schema 序列化后 ≤16 KiB；任一不满足时 `rcc mcp` 返回协议错误（exit 3），Agent `--mcp-config` 启动失败（exit 2）。

## 3. 传输与进程生命周期

- `mcp/mod.rs` 新增 `spawn_stdio`：`tokio::process::Command` 以 `stdin/stdout/stderr` 管道、`kill_on_drop(true)` 启动子进程；`0.3.12` 起 stderr 由后台任务持续 drain 并保留 2 KiB 尾部，仅协议/调用失败时输出净化后的 ≤512 字符 `MCP stderr:` 诊断（见 [53](53-mcp-stderr.md)）；通过 `rmcp` `serve_with_lifecycle((stdout, stdin), lifecycle)` 建立客户端；`cwd` 可选。
- 连接、`tools/list`、`tools/call`、`close` 每一步都受 `timeout_ms` 与 Ctrl+C 选择约束；`perform_stdio` / `list_stdio` / `call_stdio` 结束时等待子进程 200 ms 退出，仍在运行则 `kill_child`（Windows 使用 `taskkill /PID <pid> /T /F` 再 `child.kill/await`）。
- 每次操作独立启动一个子进程（Agent 启动注册时列工具一次，每次调用再次启动），不维护跨请求常驻连接；大幅简化生命周期与清理，代价是每次调用的进程启动开销（MCP-02）。
- 取消 / 超时：`call_tool` 使用 rmcp 的 cancel-on-drop 机制，超时或 Ctrl+C（`-p`/非交互）或 ESC（增强终端）丢弃 future 时向服务器发送 `notifications/cancelled`；随后等待 50 ms 让通知刷出，再关闭客户端并清理子进程。`0.3.49` 起，增强终端中 `Bridge::call` 的 `interactive` 路径把 ESC 取消也接到初始化握手与分页 `tools/list`（`request` 的 `interactive` 开关与 `request_cancelable`）；握手/列表取消只丢弃 future，不发送 `notifications/cancelled`，随后等待 200 ms 再结束子进程树；`rcc mcp` CLI、`-p`、非 TTY 与启动期 `Bridge::load` 发现仍只监听 Ctrl+C 与 timeout（见 [90](90-mcp-handshake-esc.md)）。

## 4. Agent 动态工具与审批

- **名称与解析**：`mcp__<server>__<tool>`，只允许 `[a-z0-9_-]`，总长 ≤128；`tools::parse` 将其解析为 `ToolInput::Mcp { name, arguments }`，要求参数为 JSON 对象、原始文本 ≤16 KiB，规范化后存储。
- **动态 schema**：`Bridge::schemas` 把已发现的 `ToolSpec`（全名、description 截断到 1024 字符、原始 `inputSchema`）转换为 OpenAI function 形式；`Registry::schemas` 在内置 7 工具后追加，仅当 `Kind::Mcp` 策略非 Deny 时出现。`--mcp-config FILE` 装载成功即添加 `Kind::Mcp → Ask` 规则；未传该参数时策略默认 Deny，schema 中不出现任何 `mcp__...` 工具，`tools::parse` 仍可解析但 `precheck` 返回 `Tool denied`。
- **单调用与预算**：MCP 调用必须单独提交（与内置工具或其它 MCP 混批全部返回 `Submit MCP call alone`）；`Kind::Mcp` 归入 `side_effecting`，在第 8 轮预算耗尽时整批记为 `BudgetExhausted`，不进入审批/子进程调用。
- **审批**：`Registry::prepare_mcp` 先校验 `mcp.has_tool(name)`，打印 `MCP <full_name>` 与 `args <可见化参数前缀；超过 512 字符截断并标字节数>`，再调用 `approval::confirm("mcp:<name>:<arguments>")` 要求当次六位码；拒绝返回 `Outcome::Failed("Declined")`，不计入已执行工具、不发送 `tools/call`，并进入既有连续拒绝计数（同工具同参数连续 3 次拒绝后第 4 次直接 `Tool denied: repeated ...`）。
- **执行与结果**：`Registry` 持有 `Bridge`；main 的 execute 闭包识别 `Kind::Mcp`，调用 `Bridge::call(runtime, name, arguments, live, stop)` → `call_stdio`。成功结果按内容块转为文本（非文本块 JSON 序列化）拼接后 `truncate_result` 截到 ≤16 KiB（UTF-8 边界，超出追加 `\n[mcp result truncated to 16 KiB]`，总长 16384 字节）；`isError=true` 转为 `Outcome::Failed(<截断后的文本>)`；超时 → `Outcome::Failed("MCP request timed out")`；取消 → `Outcome::Cancelled`；协议/工具错误 → `Outcome::Failed("MCP tool failed")` 等。工具错误同样受 16 KiB 预算。
- **安全边界**：`--mcp-config` 是显式信任入口，配置中的 `command` 会以当前用户权限启动子进程（无沙箱）；仅 stdio 配置允许；子进程 `stderr` 后台采集 2 KiB 尾部，仅失败时打印净化摘要（见 [53](53-mcp-stderr.md)）；每次 `tools/call` 都需逐次审批；Hooks matcher 可用 `Mcp` 分类（`hook_input` 为全名 + 参数），Pre/Post 围绕外层调用运行；`Subagent` 子注册表 `mcp` 为空（禁止子代理使用/注册 MCP）；`--mcp-config` 不持久化，`chat` 的 `/clear`、成功 `/model` 切换、`/resume` 清空 `Scope` 时撤销；`--resume` 不能与 `--mcp-config` 同用。
- **参数与别名**：`chat` / `-p` 均接受 `--mcp-config FILE`；重复传该参数返回 usage 错误；无效配置/失败启动在首轮 ask 前报错退出（exit 2）。

## 5. CLI stdio

`rcc mcp --config FILE status|list|schema|call` 使用与 Agent 相同的 `spawn_stdio` / `list_tools` / `run_action` 逻辑；`status` 行显示 `name  stdio  <version>  ready  tools=N`；`call` 的预览为 `MCP stdio <server>.<tool> {"text":...}` 后六位确认，`tools/call` 超时/取消同样有 50 ms 取消通知刷出时间与子进程清理。内存模式测试保持原样（状态行 `memory`）。

## 6. 验收与测试

- Rust 单测（`src/mcp/mod.rs` 新增 2 项 + `src/tools.rs` 新增 1 项）：stdio 配置合法/非法边界（缺 command、delay_ms、args 超限/超长、cwd、未知 transport）；结果截断（ASCII/多字节 16 KiB 边界）；`mcp__` 名称/参数解析、16 KiB 参数上限、拒绝非法 JSON/非对象/非法名称，以及未配置时 `Tool denied`、混批 `Submit MCP call alone`。
- Python 端到端（`tests/mcp_stdio.py`，8 项）：
  1. stdio CLI `list` / `status` / `schema` 与带六位确认的 `call echo`；
  2. `initialize` 模式状态行与非法 `inputSchema` 协议错误（exit 3）；
  3. Agent 动态 schema + 六位确认后调用 `mcp__demo__echo`，父收到结果；
  4. 审批拒绝时不向服务器发送 `tools/call`，父收到 `Declined`；
  5. 结果 16 KiB 截断与 `isError` 工具失败映射（连续两次审批）；
  6. 250 ms 超时返回 `MCP request timed out`，假服务器日志出现 `notifications/cancelled` 取消通知；
  7. 默认不暴露 `mcp__` 工具；缺失/重复 `--mcp-config` 在 `-p` 与 `chat` 均退出 2 且不发模型请求；
  8. 非法外部 schema 在 Agent 启动阶段被拒绝（exit 2，无模型请求）。
- 实测：Rust 63 单测 + 11 离线集成 = 74；Python 172（原 164 + 8 `mcp_stdio.py`）；合计 246；LLVM 行覆盖 **90.81%**（5465/6018）；release `rcc 0.2.7` 体积 9.80 MB。

## 7. 改动文件

- `src/mcp/mod.rs`：Config 支持 stdio 字段与校验；`perform` 抽取 `list_tools` / `run_action`；新增 `spawn_stdio`、`perform_stdio`、`list_stdio`、`call_stdio`、`Bridge`（动态 `ToolSpec` / schema / 调用）、`truncate_result`、`CallFailure`、取消通知；CLI 分派 stdio/memory；新增单测。
- `src/lib.rs`：`ToolInput::Mcp { name, arguments }`、`Kind::Mcp`（`side_effecting` 包含）。
- `src/tools.rs`：`mcp__` 名称解析与严格参数校验（≤16 KiB 对象）、动态 schema 追加、`Registry.mcp`、`readonly_child` 清空 MCP、`prepare_mcp` 审批预览、`batch` 单调用守卫与测试。
- `src/permissions.rs`：`--mcp-config FILE` 解析与装载、`Kind::Mcp → Ask`、拒绝计数键与测试。
- `src/main.rs`：usage 帮助、`hook_input` 对 `ToolInput::Mcp` 的摘要、execute 闭包 `Kind::Mcp` 分支（审批 → 调用 → 超时/取消/失败映射）。
- `src/repl.rs`：`chat` 接受 `--mcp-config FILE`（重复拒绝、随 `Scope` 清空）。
- `src/hooks.rs`：matcher 名单增加 `Mcp`。
- `Cargo.toml`：启用 tokio `process` 特性（未新增 crate；`Cargo.lock` 仅 `rcc` 版本 `0.2.6` → `0.2.7`）。
- 文档：`README.md`、`docs/README.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/21-harness-5-rounds.md`、`docs/OPEN-ITEMS.md`、`docs/review/00-index.md`、新增本文件与 [32 · review](review/32-mcp-stdio.md)。

## 8. 边界（转 MCP-02）

HTTP/SSE 传输；跨请求持久连接/连接池与启动复用；resources / prompts / sampling / tasks 扩展；OAuth / 鉴权与 HTTP 头；超大响应在截断前的整包解析内存；Unix/macOS 未实测（归 REL-01）；子代理内不开放 MCP；以及多服务器工具命名冲突（由 unique server name + empty check 防止）。`0.3.12` 已补上子进程 stderr 有界采集（2 KiB 尾部、失败时净化摘要）；`0.3.49` 起增强终端 `Bridge::call` 的握手与列表阶段也接入 ESC 取消（仅 `interactive` 路径；CLI/启动发现/非 TTY 仍只监听 Ctrl+C + timeout，见 [90](90-mcp-handshake-esc.md)）。其余见 [MCP-02](OPEN-ITEMS.md)。