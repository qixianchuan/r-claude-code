# 32 · Hooks v0.2：stdin 事件 JSON 与单 hook 超时

> 后续变更（`0.3.24`）：超限截断时追加 `…[truncated]` 标记（env 1024 / stdin 3800 总字符数不变），见 [65 · Hook payload 截断标记](65-hooks-truncation-marker.md)。

日期：2026-12-30 · 版本：`0.2.11` · 平台：Windows x86_64 MSVC（实测）

> 后续变更：`0.2.15` 为 `PreToolUse` 增加 `updated_input` 输入改写，见 [36 · Hooks v0.3](36-hook-input-rewrite.md)；`0.3.53` 起一次 hook 命令的 stdout 与 stderr 合并读取上限为 4 MiB，超过返回 `hook output exceeded 4 MiB` 并终止进程树（见 [94 · Shell 合并输出总量上限](94-shell-output-cap.md)）；`0.3.56` 起多个匹配的 `PreToolUse` 改写按前一步规范化输入链式执行，见 [97 · PreToolUse 改写链的输入衔接](97-chained-hook-input.md)。本文保留 `0.2.11` 事件通道/超时快照。

对应 [26 · Hooks v0](26-hooks-v0.md) 的后续：保留 `PreToolUse / PostToolUse / Stop` 三事件与显式 `--trust-hooks DIR` 信任模型，新增两条能力：

1. **事件 JSON 写入 stdin**：不再只依赖截断到 1024 字符的环境变量；兼容保留 `RCC_HOOK_EVENT` / `RCC_HOOK_TOOL` / `RCC_HOOK_PAYLOAD`（`RCC_HOOK_PAYLOAD` 仍截断到 1024 字符）。
2. **每个 hook 可选 `timeout_ms`**：允许按脚本缩短或延长超时（`100..=30000`，默认仍 5000 ms）。

## 配置与事件

```json
{
  "PreToolUse": [
    {"matcher": "Subagent", "command": "python probe.py", "timeout_ms": 1500}
  ],
  "PostToolUse": [
    {"matcher": "Read", "command": "python warn.py"}
  ],
  "Stop": [
    {"command": "python stop.py", "timeout_ms": 8000}
  ]
}
```

- `timeout_ms` 可省略（默认 `HOOK_TIMEOUT_MS = 5000`）；必须是 JSON 整数且位于 `100..=30000`，否则 `Hooks::load` 返回 `Invalid hook timeout`（启动失败）。非法类型、浮点等由 serde 拒绝。
- 其余校验不变：`Pre/Post` 最多 16 条/事件、总共 32 条；`command` 非空 ≤4096 字节且无 NUL；`matcher` 省略/`*`/已知工具名；`Stop` 只接受省略/`*`；配置 ≤16 KiB、拒绝链接/重解析点与未知字段。
- 事件 JSON 通过 **stdin** 传入，子进程读到 EOF；格式：
  - `PreToolUse`：`{"event":"PreToolUse","tool":"<Tool>","input":"<clamped>"}`
  - `PostToolUse`：`{"event":"PostToolUse","tool":"<Tool>","outcome":"<clamped>"}`
  - `Stop`：`{"event":"Stop","answer":"<clamped>"}`
- stdin 中字段上限 **3800 字符**（UTF-8 编码后整体 ≤16 KiB，`MAX_STDIN_PAYLOAD_BYTES = 16 KiB`）；环境变量 `RCC_HOOK_PAYLOAD` 仍保留 `1024` 字符上限以兼容旧脚本并避免环境块膨胀。`RCC_HOOK_EVENT` / `RCC_HOOK_TOOL` 继续提供事件名与工具名（Stop 的工具名为空串）。
- 子进程 stdin 通过独立写线程写入，写完后 drop 形成 EOF；超时/取消时先终止进程树，写线程随之返回并被 join，避免阻塞主循环。

## 行为保持

- 判定输出协议、Pre 失败关闭（整批跳过）、Post 仅告警、Stop 阻断 meta 重试、32 KiB 每流输出上限与取消检查均不变。
- 每个 hook 的实际超时 = `entry.timeout_ms.unwrap_or(默认/测试覆盖值)`；因此旧测试的 `pre_tool_use_with_timeout` 覆盖机制仍可在未配置 `timeout_ms` 时生效。
- `PreToolUse` / `PostToolUse` / `Stop` 仍在主流程同步执行；`Stop` 仍包在 interruptible 中。仍不支持异步 hooks、输入改写、更多事件或 UI 开关。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/shell.rs` | 新增 `run_with_env_input`，可选 stdin 文本、写线程与原有超时/取消/进程树清理统一；`run_with_env` 委托 `None` 保持兼容 | `run_with_env`(137)、`run_with_env_input`(148) |
| `src/hooks.rs` | `Entry.timeout_ms` 与范围校验；Pre/Post/Stop 生成环境变量/ stdin 两份 payload；`run_entry` 写 stdin 并按单 hook 超时执行 | 常量(20–29)、`Entry`(48)、校验(93)、`pre_payloads`(290)、`payload_pair`(299)、`run_entry`(约 330) |

## 测试与验收

- Rust 新增 2 项单测：`event_payloads_keep_env_bounded_and_stdin_full`（2000 字符 input 在 env 截为 1024、stdin 完整保留；5000 个四字节 emoji 时 stdin 字段截为 3800 且序列化 ≤16 KiB）、`per_hook_timeout_override_is_fail_closed`（配置 `timeout_ms: 150` 的睡眠 hook 返回 `timed out after 150 ms`）；`load_rejects_missing_and_invalid_config` 追加 `0/99/30001` 拒绝与 `100` 接受校验。
- Python `tests/hooks.py` 新增 `test_pre_stdin_carries_full_event_while_env_stays_bounded`：真实 hook 子进程从 stdin 读到 2000 字符 `Subagent` prompt 并阻断，同时验证 `RCC_HOOK_PAYLOAD` 仍为 1024 字符。
- 全量：Rust **84**（73 单测 + 11 离线集成）+ Python **181** = **265** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 181 项 Python）。
- LLVM 行覆盖 **6229/6779 = 91.89%**（门限 85%）。
- Release `rcc 0.2.11`，10,311,680 字节（9.83 MB）。

## 已知边界（转 HOOK-02）

- 仍不支持修改工具输入、异步 hooks、自定义总时长上限、额外事件（如会话开始/结束）或 UI 开关。
- stdin JSON 字段最多 3800 字符（整体 ≤16 KiB）；更长的 prompt/命令/结果会被截断并追加 `…[truncated]` 标记（`0.3.24` 起），环境变量 `RCC_HOOK_PAYLOAD` 仍为 1024 字符兼容口径（截断同样带标记）。
- `PreToolUse` 同步执行，Ctrl+C 需等当前 hook 批次结束或单 hook 超时（最长 30 s）；`Pre` 失败关闭仍会跳过同批只读调用；Post 失败仅告警。
- 每个 hook 单独计时，没有总时长预算；Unix 分支未实测（REL-01）。
