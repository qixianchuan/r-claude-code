# R201–220 · MCP 进程内协议验证

|工作项|调研与取舍|验收条件|
|---|---|---|
|201–203|Java `McpClient.java:38–42,134–159` 使用 2025-03-26 的 `initialize` → `notifications/initialized`。官方 [2026-07-28 稳定发布](https://github.com/modelcontextprotocol/modelcontextprotocol/releases/tag/2026-07-28) 与 [变更说明](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/2026-07-28/docs/specification/2026-07-28/changelog.mdx) 改为 `server/discover` 和每请求 `_meta`。[Rust SDK 3.17.1](https://github.com/modelcontextprotocol/rust-sdk/tree/rmcp-v3.17.1) 提供两套生命周期|显式选择 discover 或旧式 initialize；不自动尝试另一个服务|
|204–209|JSON-RPC 2.0、受限配置、Tokio duplex 内存传输|仅接受内存模拟服务，拒绝 URL、命令、未知字段和重复名称；不自动读取项目配置|
|210–213|协议版本与 tools 能力、分页、工具调用|逐帧验证请求顺序、标识、错误和模拟返回值|
|214–217|按服务限定模型工具名，转换双协议 Schema；独立审批，CLI 与 /mcp 可离线查看|拒绝未知工具与参数、取消或拒绝不发 tools/call，每次调用重新确认|
|218–220|超时、取消、协议错误、回归|使用进程内测试服务，不启动外部程序、不连接外部 MCP 地址；与模型自动调度、stdio 和 HTTP 分阶段验收|

## 实现决定

1. `src/mcp/mod.rs` 使用官方 `rmcp 3.17.1` 的 `client`、`transport-async-rw`，不编译 SDK 的外部进程和 HTTP 传输功能。`src/mcp/mock.rs` 实现独立的进程内 JSON-RPC 对端，经 Tokio duplex 交换换行分隔的消息。使用 SDK 的传输抽象；本阶段执行入口仅接收 DuplexStream。SDK 依赖要求 Rust 1.88 或更新，项目建议使用当前 stable。
2. `discover` 启动只调用 `server/discover`，后续请求必须有版本、客户端信息和能力元数据。`initialize` 路径必须收到无 ID 的 initialized 通知才允许列举。两种路径均核对版本与 tools 能力。模拟端固定每页 1 个工具、共两页；客户端最多取 8 页，合并后上限 64，拒绝重名。参见[官方工具规范](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/2026-07-28/docs/specification/2026-07-28/server/tools.mdx)。
3. 配置最多 16 KiB、1–8 个服务，名称 1–24 位小写 ASCII 字母、数字和中间连字符。拒绝未知字段、重复名及不支持的传输。`delay_ms` 是每条模拟响应前的延迟（默认 0，最多 30000），用于故障注入。`timeout_ms` 为 10–30000，分别限制每个服务的握手、整组分页、单次调用和关闭。等待输入审批不计时。Ctrl+C 取消协议等待，命令结束时释放本地运行时；不承诺外部服务端的取消交付。
4. CLI 采用 `server.tool`，导出模型名 `mcp__server__tool`。两个服务均可公开 echo，不会混淆。模型 Schema 不自动注入请求；`/mcp` 仅由用户显式触发。配置路径含空格时使用 PowerShell 的 `rcc mcp --config '文件路径' list`。REPL 的配置路径不解析 Shell 引号。
5. `src/approval.rs` 复用原编辑确认逻辑，预览参数后逐次确认；关闭标准输入或拒绝时禁止序列化调用。CLI：0 成功，2 用法、配置或拒绝，3 协议不匹配，5 超时或调用失败，130 取消。`RCC_LOG=trace` 可看模拟端收到的方法名，审批预览会显示参数。

## 验收场景

`0.2.0-dev.9`，实现 `dafd7d5`。Windows 本机 `scripts/verify.py` 通过格式、严格 Clippy、40 单元 + 10 离线集成 + 139 Python 测试，共 189 项。Python 在 Debug、Release 和显式 MSVC x64 目标分别通过，ConPTY 单列。覆盖率脚本由顶层 glob 改为递归，重跑确认 `src/mcp/mod.rs` 95.41%、`src/mcp/mock.rs` 92.65% 行覆盖。LLVM 含内联测试与 ConPTY 总行覆盖 3732/3991（93.51%）、函数 95.72%、区域 90.28%，未测分支。开发包 EXE 9,499,648 字节。新增依赖带来体积和首次编译成本。未验证外部 MCP、真实供应商、跨平台或远程 CI。

`tests/mcp.py` 使用临时用户目录，移除两个模型密钥。验证默认状态、旧版握手、双服务分页和 Schema、非法配置、无效参数、EOF 与拒绝、批准、超时及 REPL。`tests/network.py` 单独开启隔离控制台，在观察到 `server/discover` 后发送 Ctrl+C，要求两秒内返回 130 且无模型请求。Rust 单测以独立对端检查拒绝后的真实方法序列、缺少能力时不拉清单、协议顺序、名称及 `_meta`。
