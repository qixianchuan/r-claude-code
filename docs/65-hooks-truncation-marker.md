# 65 · Hook payload 截断标记（HOOK-02 第三批）

日期：2026-12-31 · 版本：`0.3.24` · 平台：Windows x86_64 MSVC

`clamp` 原先静默把 hook 事件字段截到上限：`RCC_HOOK_PAYLOAD` 环境变量 1024 字符、stdin 事件 JSON 3800 字符。hook 脚本无法区分“内容本来就这么长”与“被截断了”。本批在发生截断时追加固定后缀 `…[truncated]`，总字符数仍不超过原上限。

## 行为

- `src/hooks.rs` 新增 `const TRUNCATED_SUFFIX: &str = "…[truncated]";`（12 字符）。
- `clamp(text, max_chars)`：
  1. 先过滤 `\0` 得到字符序列；若长度 ≤ `max_chars`，原样返回（恰好等于上限不加标记）。
  2. 否则保留前 `max_chars - 12` 字符并追加 `…[truncated]`，总字符数仍为 `max_chars`。
  3. 若调用方 `max_chars < 12`（当前常量 1024/3800 不会出现），返回后缀前 `max_chars` 字符，不 panic。
- `payload_pair` 的 env（`MAX_PAYLOAD_CHARS=1024`）与 stdin（`MAX_STDIN_PAYLOAD_CHARS=3800`）共用 `clamp`，两处截断都带标记；JSON 字段名、事件名、16 KiB stdin 字节上限（`debug_assert`）不变。
- 未截断的 stdin 字段（如 2000 字符 `Subagent` prompt）仍完整无标记；`RCC_HOOK_PAYLOAD` 的 2000 字符 input 截为 1024 且以 `…[truncated]` 结尾。

## 边界

- 截断后的保留内容比旧实现少 12 字符（为后缀让位）；依赖截断后精确前缀/长度的 hook 脚本需适配。
- 先过滤 `\0` 再判断长度；含大量 NUL 的输入与旧实现计数略有差异（NUL 在 prompt/命令中本就被上层拒绝或罕见）。
- 后缀只是可读提示：真实内容若本来以 `…[truncated]` 结尾无法区分，不应用于机器判定。
- 仅修改 payload 内容，不改变 hook 决策协议、超时/取消/改写流程与退出码。

## 测试与实测

- `src/hooks.rs::tests::event_payloads_keep_env_bounded_and_stdin_full`：2000 字符 input 的 env 字段仍 1024 字符并 `ends_with(TRUNCATED_SUFFIX)`；stdin 未超限的 2000 字符仍完整；5000 个 emoji 的 stdin 字段 ≤3800 字符、以 `…[truncated]` 结尾且序列化 ≤16 KiB。
- 全量 `python scripts/verify.py`（Debug/Release）通过：Rust **119（108 单测 + 11 离线集成）+ Python 219 = 338**（总数不变）。
- `python scripts/coverage.py`：LLVM 行覆盖 **8418/9095 = 92.56%**（门槛 85% 通过）。
- Release `rcc.exe` **10,714,112 字节（10.22 MB）**，`rcc --version` = `0.3.24`。
- 真实模型未重跑（Moonshot 余额 0，Anthropic `R2` 返回 HTTP 429；最近真实通过仍为 `0.3.2` 8/8）。
