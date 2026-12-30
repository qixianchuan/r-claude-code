# 32 · MCP stdio 与动态工具复核（`0.2.7`）

日期：2026-12-30 · 基线：`8290520`（`0.2.6`） · 目标：`0.2.7` · 对应需求：[28 · MCP stdio](../28-mcp-stdio.md)、[21 · 第 5 轮 D5.2](../21-harness-5-rounds.md)

## 改前 review（设计与风险清单）

1. **显式信任**：`--mcp-config FILE` 启动配置中的外部进程，属于高信任入口；不自动扫描项目/默认配置；Agent 仅接受 `stdio` 服务器（拒绝夹带 `memory` mock）；路径无效/配置非法/外部 schema 非法一律在模型请求前失败。
2. **外部 Schema 校验**：`tools/list` 结果必须限数量/唯一/合法名、`inputSchema.type == object`、schema 大小；`mcp__` 工具名严格 `[a-z0-9_-]`，参数必须是 JSON 对象且 ≤16 KiB；未知/未注册工具在策略层 Deny。
3. **动态注册与 Ask 权限**：`Bridge` 在 `permissions::registry` 装载，动态 schema 追加到模型工具表；`Kind::Mcp` 必须默认 Deny、配置装载后只能映射为 `Ask`，不能绕过六位确认；`prepare_mcp` 预览必须显示完整工具名与有界参数，确认 hash 绑定工具名+参数。
4. **预算与单调用**：MCP 调用可能任意副作用，必须与 Shell/Edit/Write 同样单调用轮并把 `Kind::Mcp` 纳入 `side_effecting`（最后一轮不派发）；结果（包括 `isError` 文本）截断到 16 KiB 且 UTF-8 边界安全；重复拒绝沿用 `DenialTracker`。
5. **传输与清理**：stdio 子进程用 `tokio::process` 管道、`stderr=null`、`kill_on_drop(true)`，连接/列表/调用均受 `timeout_ms` 与 Ctrl+C；结束后等待 200 ms 再杀进程树（Windows taskkill /T /F）；不保留常驻连接（v0 每次操作新建进程）以降低生命周期复杂度。
6. **远端取消交付**：调用失败于超时/取消时须给服务器发送 `notifications/cancelled`；利用 rmcp `call_tool` 的 cancel-on-drop guard，丢弃 future 后等待 50 ms 刷出通知再 close/kill；需有假服务器日志断言。
7. **兼容与隔离**：`rcc mcp` 原有 memory 配置/status/list/schema/call 行为与测试保持；Agent 不传 `--mcp-config` 时工具表不变；`Subagent` 子注册表 `mcp` 清空；Hooks matcher 增补 `Mcp`；`chat` 的 `Scope` 清空撤销 MCP 配置；CLI `mcp` 继续支持 memory。

## 改后 review（发现与修复）

1. **Clippy 手写前缀（已修复）**：`tools::parse` 先 `starts_with("mcp__")` 再 `name["mcp__".len()..]` 被 `clippy::manual_strip` 拒绝；改为 `if let Some(rest) = name.strip_prefix("mcp__")`，行为不变。
2. **`RunningService` 生命周期类型（已修复）**：`serve_with_lifecycle` 根据 mode 返回不同 `RunningService<RoleClient, S>`；初版 helper 固定 `S=()` 导致编译错误。把 `list_tools` / `run_action` 泛型化为 `S: rmcp::Service<RoleClient>` 后两种 mode 共用。
3. **`wire_args` 返回类型（已修复）**：`ToolInput::Mcp` 的 `arguments` 已是 JSON 字符串，直接混入 `json!` 分支导致类型不匹配；改为先返回字符串。
4. **配置校验细节（已修复）**：初版 `args` 数量判断写反（`!(1..=32).contains && !is_empty`）；改为 `args.len() > 32` 拒绝；新增合法/非法 stdio 配置单测覆盖缺 command、`delay_ms`、超长/超多 args、非法 cwd 与未知 transport。
5. **测试夹具问题（已修复，非产品缺陷）**：
   - 新增单测初版把 `timeout_ms` 与 Server 字段放在同一对象，导致合法配置被测试自己判错；改为 `servers` + 顶层 `timeout_ms`。
   - 假 stdio 服务器的 `server/discover` 结果缺少 modern 协议的 `ttlMs` / `cacheScope`，rmcp 返回协议错误；补齐后 CLI 与 Agent 用例全部通过（与 `mock.rs` modern 字段一致）。
   - 测试请求索引/继承等测试辅助问题均在自测阶段修正。
6. **逐项复核通过**：
   - `Bridge::load` 对 memory 服务器拒绝；`list_tools` 校验 schema 类型与 16 KiB 上限；`tools::parse` 对 `mcp__` 非法名称/非对象/超限参数返回 None；未知/未配置工具在 `precheck` 阶段 `Tool denied`；混批返回 `Submit MCP call alone`，最后一轮由 `side_effecting` 拦截。
   - 审批预览与确认：`prepare_mcp` 打印全名与可见化参数（超 512 字符截断），确认标签含工具名+参数；拒绝时无 `tools/call`（假服务器日志无 `call:echo`），父收到 `Declined`。
   - 超时路径：250 ms 超时后父收到 `MCP request timed out`，假服务器日志出现 `cancel:`（`notifications/cancelled`），子进程被清理；结果 16 KiB 截断与 `isError` 映射通过；`call:big` 截断文本以标记结尾且 ≤16384 字节。
   - 隔离：`readonly_child` 设置 `mcp: Bridge::empty()`；`--mcp-config` 缺失/重复在 `-p` 与 `chat` 均 exit 2 且模型请求数为 0；未传参数时 schema 无 `mcp__` 工具；非法外部 schema Agent 启动失败 exit 2。
   - 既有 `tests/mcp.py`（9 项 memory 回归）全部通过。
7. **剩余非阻塞边界（写入 [MCP-02](../OPEN-ITEMS.md) 与 [28](../28-mcp-stdio.md)）**：每次 list/call 独立启动子进程、无持久连接/连接池；不支持 HTTP/SSE、resources/prompts/sampling/tasks、OAuth/HTTP 头、stderr 采集；握手/列表阶段 ESC 取消未接入（仅 Ctrl+C + timeout）；超大响应截断前仍整包读入内存；Unix/macOS 未实测。

## 验证记录

| 项目 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --offline --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --offline --locked` | Rust 63 单测 + 11 离线集成 = 74 通过 |
| Python | 172 项通过（原 164 + `tests/mcp_stdio.py` 8 项）；`scripts/verify.py` Debug 172 + Release 172 通过 |
| 覆盖率 | LLVM 行覆盖 5465/6018 = 90.81%（`scripts/coverage.py` gate 85% 通过） |
| Release | `rcc --version` = `0.2.7`；体积 9.80 MB |
| 兼容性 | 既有的 memory MCP 9 项测试、全部旧 Rust/Python 测试通过；`tokio` 仅增加已有依赖的 `process` feature |

**结论**：stdio 范围内无阻塞问题，可以提交推送；MCP-01 的 stdio 子项关闭，剩余扩展面转 MCP-02。