# R141–160 · 两种模型协议与切换边界

## 调研与计划

|工作项|依据与设计|验收|
|---|---|---|
|141–142|Java `Providers.java`、`AnthropicProvider.java`；[OpenAI SDK Chunk](https://github.com/openai/openai-python/blob/main/src/openai/types/chat/chat_completion_chunk.py) 中 tool_calls 与 finish_reason 分开|OpenAI 默认行为回归|
|143–144|[Anthropic 请求类型](https://github.com/anthropics/anthropic-sdk-python/blob/main/src/anthropic/types/message_create_params.py)、[流处理](https://github.com/anthropics/anthropic-sdk-python/blob/main/src/anthropic/lib/streaming/_messages.py) 及 [client](https://github.com/anthropics/anthropic-sdk-python/blob/main/src/anthropic/_client.py)：顶层 system、必填 max_tokens、索引块、累计 output_tokens|共享字节分帧，分别要求 `[DONE]` 或 `message_stop`；截断不执行|
|145–147|RCC_PROVIDER 默认 openai，分别使用两套环境；静态配置目录，每个协议一个默认模型，可明确覆盖 ID|缺密钥不回退、不探测远程；doctor、状态行显示当前选择|
|148–151|保留共同的预算与授权流程，发送前转换 Messages 请求；按块拼接 JSON，失败工具标记 is_error|文本、并行工具、跨块参数、单次审批规则、历史结果回放|
|152–154|输入与最后上报的累计输出合计；流内错误只显示固定诊断；共享网络取消路径|避免重复计数、密钥泄露和等待 EOF；超时、Ctrl+C|
|155–157|`/models` 列本地配置；`/model` 查看或按 provider[:id] 选择|配置无效保留原状态，成功切换后清空权限、历史视图和压缩模式；恢复仍按端点与模型核对|
|158–160|合成数据回环测试及完整回归|Windows Debug/Release、ConPTY、覆盖率与候选包|

SDK 文件通过 GitHub contents API 抽读；官方文档网页本次未返回可解析正文。仅实现普通文本与客户端工具，未开启扩展思考、服务端工具、多模态或缓存控制。无自动密钥探测、模型枚举、失败转发或计费重试。

## 协议边界

`Config` 根据选择只加载对应密钥，默认仍是 OpenAI。`Provider` 按协议构造 HTTP 头和解码器，两个协议共用请求预算、客户端、超时和取消。内部先按已有消息结构估算成本，Messages 发送前转换成顶层 system、input_schema 和工具内容块；估算不包含不同供应商的精确模板开销。Messages 的 `max_tokens` 取窗口的 1/8 向上取整，最多 4096。输入用量来自 `message_start`，输出取最后一个累计 `message_delta`，缺失时按未知统计，不推算账单。`RCC_INCLUDE_USAGE` 仅适用于 OpenAI。

`message_stop` 前不派发调用。未知块、错序、缺少完成事件和不匹配的停止原因均拒绝；不支持的扩展事件可能触发协议错误。服务端 error 事件不回显原始内容。混合文本和工具轮可即时预览文本，当前内核后续只回放已配对的工具块，最终问答沿用旧版会话格式。

`/model` 使用本进程选择，切换成功清空历史视图、文件和 RCC.md 授权。保存模式下旧日志仍在，`--no-save` 时旧历史直接移除。切换验证只检查配置，不联网试用新模型。切换失败不更改选择。恢复仍按具体 HTTP 端点与模型标识验证；模型后缀覆盖不会写回环境。

## Windows 开发包复核

`tests/providers.py` 在 `x86_64-pc-windows-msvc` Release 目标通过 12 项专用测试，包含双协议 1 秒静默超时、消息块、授权、切换、模型 ID 覆盖和会话重启。首次超时用例因模拟服务没有等待事件而提前断流，修复测试装置后通过。独立控制台 Ctrl+C 用例位于 `tests/network.py`。Windows ConPTY 工具交互回归通过；目标程序 5,974,528 字节。没有向真实 API 发送请求，未验证真实账号、其他系统或远程 CI。
