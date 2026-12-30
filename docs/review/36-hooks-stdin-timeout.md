# 36 · Hooks stdin 事件与单 hook 超时复核（HOOK-02）

日期：2026-12-30 · 版本：`0.2.11` · 基线：`92865fc`（`0.2.10`） · 平台：Windows x86_64 MSVC

对应需求：[32 · Hooks v0.2：stdin 事件 JSON 与单 hook 超时](../32-hooks-stdin-timeout.md)、[26 · Hooks v0](../26-hooks-v0.md)。

## 改前评审

- **范围**：在不破坏既有 `RCC_HOOK_EVENT/TOOL/PAYLOAD` 环境变量协议的前提下，为 hook 子进程 stdin 提供同一事件 JSON（有界 ≤16 KiB），并给 `hooks.json` 的每条 entry 增加可选 `timeout_ms`（100..=30000，默认 5000）；覆盖 Pre/Post/Stop 三事件。
- **风险 1：兼容性**：旧 hook 脚本可能依赖环境变量并忽略 stdin；保留环境变量不变（payload 仍 1024 字符），新能力追加而不替换。旧测试与脚本继续通过。
- **风险 2：stdin 写阻塞/死锁**：若脚本不读 stdin，父进程同步 `write_all` 可能阻塞；若 stdout 管道同时填满又会互锁。决策：`shell::run_with_env_input` 在启动 stdout/stderr 排空线程后，用独立线程写 stdin 并 drop；主循环继续按 10 ms 轮询等待/超时/取消；超时或取消先杀进程树，写线程随管道关闭返回并被 join。
- **风险 3：事件 JSON 过大**：直接把完整 prompt/command 写入 stdin 可能撑大内存或阻塞。决策：stdin 字段限制 3800 字符（四字节 UTF-8 最坏约 15.2 KiB，加 JSON 键值后仍 ≤16 KiB 常量 `MAX_STDIN_PAYLOAD_BYTES`），环境变量维持 1024 字符；用单测覆盖最坏 emoji 情形。
- **风险 4：超时被配置成 0/超大或影响旧测试**：加载时校验范围 `100..=30000`；实际超时取 `entry.timeout_ms.unwrap_or(传入默认/覆盖值)`，旧单测的 `pre_tool_use_with_timeout(...,150)` 在未配置 entry timeout 时仍生效。
- **风险 5：参数过多**：`run_entry` 初版 8 个参数触发严格 Clippy `too_many_arguments`；改为传入 `(env_payload, stdin_payload)` 元组降为 7 参，保持职责清晰。

## 改后复核

- `shell::run_with_env_input`（`src/shell.rs:148`）：`stdin(if stdin_text.is_some(){piped}else{null})`；spawn 后取 stdout/stderr 启动 drain 线程；`stdin_text.map(...)` 启动写线程（`write_all` 后随 `ChildStdin` drop 发送 EOF）；等待循环逻辑与现有 `run_with_env` 相同（取消检查、`try_wait`、deadline、`stop()` 杀进程树）；结束后 join 写线程与 drain 线程。`run_with_env` 委托 `None`，Shell 工具及旧调用零行为变化。
- `hooks::Entry`（`src/hooks.rs:48`）新增可选 `timeout_ms: Option<u64>`；`validate_entries` 对 `Some(ms)` 检查 `100..=30000` 并返回 `Invalid hook timeout`；serde `deny_unknown_fields` 仍拒绝未知字段，类型错误在 JSON 解析阶段拒绝。
- payload 生成（`src/hooks.rs:290-318`）：`payload_pair` 根据事件/工具/字段分别构建 env 版（`clamp 1024`）与 stdin 版（`clamp 3800`）；Stop 不含 `tool` 字段，Pre/Post 保留原结构；`debug_assert!(stdin_payload.len() <= 16 KiB)` 仅在调试构建辅助，长度由字符上限和 UTF-8 上界保证。
- `run_entry`：实际超时 `entry.timeout_ms.unwrap_or(timeout_ms)`；env 变量仍传 `RCC_HOOK_EVENT/TOOL/PAYLOAD`，stdin 传 stdin payload；超时错误文案沿用 `hook timed out after {ms} ms`，Pre 仍 fail-closed。
- **测试结果**：Rust 73 单测 + 11 离线集成 = 84；Python 181（`tests/hooks.py` 新增 1 项真实 hook 读取 stdin 2000 字符 prompt 并阻断）；`scripts/verify.py` 通过；LLVM 行覆盖 6229/6779 = **91.89%**；Release `rcc 0.2.11` 10,311,680 字节（9.83 MB）。

## 非阻塞观察

1. stdin 字段超过 3800 字符直接截断，无截断标记或字段说明；如需完整长 prompt，应在脚本里结合工具调用参数或后续扩展事件文件通道，当前文档已写明上限。
2. 写线程在子进程长时间不读 stdin 且不退出时会一直存活，直到超时/取消杀进程树后 join；不会泄漏到主流程，但极端情况下最多占用一个线程至单 hook 超时（≤30 s）。
3. 环境变量 `RCC_HOOK_PAYLOAD` 仍为 1024 字符，和 stdin 的 3800 字符上限不同；文档与测试明确区分，避免脚本误以为 env 为全量。
4. 仍无总时长预算、异步 hooks、输入改写或额外事件，保留在 HOOK-02。

## 结论

**通过，可提交。** HOOK-02 的 stdin 事件通道与单 hook `timeout_ms` 落地；异步、输入改写、总预算与额外事件继续挂 HOOK-02。
