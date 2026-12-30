# 37 · 子代理 token 计入父用量（SUBAGENT-01）

日期：2026-12-30 · 版本：`0.2.16` · 平台：Windows x86_64 MSVC（实测）

对应 [27 · 只读同步子代理](27-subagent-v0.md) 的后续：子代理内部模型请求消耗的 token 不再被丢弃，而是汇入父轮次的 `/usage` 统计与持久化 `Pair.usage`；子上下文预算、无流式预览、不注入父 `RCC.md`、不运行内层 Hooks 等 v0 语义保持不变。

## 行为

- 子代理内部的每次模型请求使用独立的本地 `Usage` 累计：
  - 服务端上报 `usage.total_tokens`：累加 `tokens`；
  - 未上报（流结束仍无 usage）：`missing += 1`；
  - 无论子代理最终是完成、失败还是取消，只要 `try_run` 返回，就把子 `Usage` 汇入父轮次（`merge` 使用 `saturating_add`，不抛错）。
- 父轮次 `Usage` 保存的是**外层请求 + 所有子代理内部请求**的合计：
  - `/usage` 的 `reported_tokens` 与 `missing_requests` 都包含子请求；
  - 外层只读 `Usage.last`（上下文统计，用于 `compressed`/上下文提示）只由父 provider 请求更新，子请求不覆盖它；
  - 同一父轮内多次调用 `Subagent` 时，每次调用独立累计后依次汇入父 `Usage`，不会互相覆盖。
- 无头 `-p` 路径没有 `/usage`，`usage` 为 `None`，行为与旧版一致；子代理本地仍使用 `context::History::default()`，不携带父对话历史。
- 子请求的 token 仍来自服务端上报（或缺失计数），不是本地 tokenizer 估算，也不等于账单；`/context` 的预算估算仍只看父上下文。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/session.rs` | `Usage::merge`：饱和累加 `tokens` / `missing`，不触碰 `last`；新增单测验证饱和与 `last` 保留 | `merge`(34) |
| `src/subagent.rs` | `run` 新增 `usage: Option<&mut Usage>`；内部创建 `child_usage` 并传给 `provider.request`；`try_run` 结束后把子统计 `merge` 到父 `usage` | 42、62、87 |
| `src/main.rs` | `ask` 把 `usage` 放入 `RefCell<Option<&mut Usage>>`，使模型请求闭包与工具执行闭包可先后借用；`Subagent` 分支传入 `usage.as_deref_mut()` | 161、321 |
| `src/main.rs` | `--allow-subagent` 帮助文案注明子请求 token 计入父 `/usage` | USAGE |

## 测试与验收

- Rust 新增 `usage_merge_saturates_and_preserves_parent_stats`：`tokens` 饱和到 `u64::MAX`，`missing` 累加，父 `last` 字段保持不变。
- Python `tests/subagent.py::test_subagent_usage_counts_toward_parent`：聊天交互触发 `Subagent`（4 次模型请求）：
  - 父请求 1 上报 10、子 Read 上报 20、子最终回答缺失 usage、父最终回答上报 40；
  - `/usage` 输出 `reported_tokens=70 missing_requests=1`，验证 `10+20+0+40` 与缺失计数均包含子请求。
- 全量：Rust **88**（77 单测 + 11 离线集成）+ Python **187** = **275** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 187 项 Python）。
- LLVM 行覆盖 **6515/7088 = 91.92%**（门限 85%）。
- Release `rcc 0.2.16`，10,344,960 字节（9.87 MB）。

## 已知边界（SUBAGENT-01 剩余）

- 仍不支持后台/异步/并发子代理、worktree、模型或工具子集选择、`description` 字段或结构化返回。
- 子请求仍无流式预览，不注入父 `RCC.md`、不运行项目 Hooks（外层 Pre/Post Hook 只看到 `Subagent` 调用本身，内层 Stop 不运行）。
- 子代理仅靠子注册表限制为只读三工具，不是 OS/进程隔离；子工具执行中取消仍在下一次检查点生效。
- 子请求成本只汇总 `tokens`/`missing`，不区分输入/输出 token、缓存、模型或多模型单价；无法给出账单金额。
- Windows 已实测，Unix/macOS 归 REL-01。
