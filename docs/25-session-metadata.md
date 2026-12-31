# 25 · Pair 可选元数据与清理策略（L4 / STORE-01）

日期：2026-12-30 · 版本：`0.2.4` · 平台：Windows x86_64 MSVC

> 后续变更：`0.2.13` 增加会话存储写失败时降级为内存会话继续交互（完整性错误仍失败闭合），见 [34 · 会话保存失败降级](34-session-save-fallback.md)；`0.2.18` 增加降级后的 `/save` 人发起重试落盘，见 [39 · 会话保存重试](39-session-save-retry.md)；`0.3.10` 增加 `/export PATH` 只读导出当前内存问答为 Markdown，见 [51 · 会话导出](51-session-export.md)；`0.3.11` 增加 `/sessions prune KEEP` 手动清理当前目录旧会话（不删 `.lock`、检查点、其它目录或损坏会话），见 [52 · 会话清理](52-session-prune.md)；本文保留 `0.2.4` 元数据/清理策略快照。

对应 [21 · Harness 五轮学习](21-harness-5-rounds.md) 第 4 轮 D4.1：会话日志保持 `Pair` 行格式，仅增加向后兼容的可选字段，不重做 transcript、不换日志协议。旧日志（无新字段）可直接读取；新日志在字段为空时仍按旧格式输出。

## `Pair` 可选字段

`src/session.rs:35-52`：

| 字段 | JSON 键 | 类型 / 默认 | 写入条件与含义 |
|---|---|---|---|
| 已有 | `question` / `answer` / `usage` / `at` | 原样 | 保持原有顺序与语义 |
| 工具名 | `tools` | `Vec<String>`；缺失按 `[]`；空时不序列化 | 该次成功问答历史中实际执行过的工具名（按首次出现顺序去重，如 `["Read","Edit"]`） |
| 结果摘要 | `result_summary` | `Option<String>`；缺失按 `None`；空时不序列化 | 每次工具调用的 `工具:状态` 列表（最多 16 条，`ok` / `failed` / `cancelled` / `invalid_stop` / `budget_exhausted`），例如 `"Read:ok, Edit:ok"` |
| 压缩标记 | `compressed` | `bool`；缺失按 `false`；`false` 不序列化 | 该次问答最后一次模型请求的 context 估算中 `excerpts > 0`（实际使用了本地压缩摘录模板） |

- 反序列化逐字段 `#[serde(default)]`，未知字段不拒绝（保持旧日志与未来字段兼容）。
- 空字段（`tools=[]`、`result_summary=None`、`compressed=false`）因 `skip_serializing_if` 不写入 JSON，简单纯文本问答的日志行与旧版完全一致。
- `Pair::cost()`、历史选择/压缩算法、会话摘要/列表、`Memory` 大小限制模型均未改变语义；`size_of::<Pair>()` 随新增字段自然变大（`--no-save` 内存上限按新结构计算）。
- `Session::remember` 保持旧签名（默认空元数据，供既有调用/测试使用）；`Session::remember_with_meta` 接收 `PairMeta`，`repl` 在保存成功问答时从 `run.history` 与 `usage.last.excerpts` 生成元数据（`src/repl.rs:343-380`）。
- 会话日志 `Meta.version` 仍为 `1`：新字段全部可选，无需迁移或重写旧文件。

## 清理与保留策略（文档约定）

- **不自动过期**：`%LOCALAPPDATA%\.rcc\sessions` 与 `%LOCALAPPDATA%\.rcc\checkpoints`（非 Windows 为 `$HOME/.rcc/`）下的明文文件不会自动删除；需要清理时由用户手动删除对应 `.jsonl`、`.lock` 或检查点文件。
- **单会话上限**：日志 ≤16 MiB（追加超限报 `Session full; use /clear`）；每会话 ≤100,000 对完整问答；`--no-save` 内存模式同样按 16 MiB 估算上限。达到上限后 `/clear` 开新会话，旧日志保留在原目录直到手动清理。
- **截断/损坏边界**：加载时不完整尾行不视为损坏；首次追加仅复制有效前缀到临时文件修复并打印 `Repaired incomplete session tail`；外部修改检测失败会拒绝继续写入。
- **工具结果与授权不落盘**：`Pair` 只保存工具名与短状态摘要，不保存工具参数、完整输出、文件内容或授权；恢复会话不会重新执行工具。
- **敏感信息提示**：问答文本与检查点可能包含代码或私密信息；清理前确认无保留价值，共享机器上注意目录权限。

## 源码位置（当前行号）

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/session.rs` | `Pair` 可选字段、`PairMeta`、`remember_with_meta`、兼容性单测 | `Pair`(35)、`PairMeta`(48)、`remember`(388)、`remember_with_meta`(398)、`pair_optional_metadata_is_backward_compatible`(516) |
| `src/repl.rs` | 从 `run.history` 提取工具名/状态摘要并传 `compressed` | 历史遍历(343)、`PairMeta`(363)、`remember_with_meta`(375) |
| `tests/session.py` | 端到端断言新字段与旧日志兼容 | 压缩标记断言(256-257)、`test_pair_optional_metadata`(259) |

## 测试与验收

- Rust 新增 1 项单测 `session.rs::pair_optional_metadata_is_backward_compatible`（旧行默认值、空字段省略、完整字段 roundtrip）；Rust 合计 50 单测 + 11 离线集成 = 61。
- Python 新增 `tests/session.py::test_pair_optional_metadata`（工具调用保存 `tools=["Read"]`、`result_summary="Read:ok"`、`compressed` 不出现），并在 `test_compact_is_local_and_reversible` 断言压缩问答保存 `compressed=true`、非压缩问答省略该键；旧格式 100,000 行日志测试 `test_many_short_pairs` 继续通过。Python 合计 151。
- 合计 212 项测试；LLVM 行覆盖 4266/4687 = **91.02%**（`session.rs` 404/431 = 93.74%）。`scripts/verify.py`（格式、严格 Clippy、Rust 61、Debug 151、Release 151）通过；release 0.2.4 体积 9.22 MB。

## 边界

- 元数据只描述已成功保存的问答；失败/取消的轮次不保存 `Pair`，不记录。
- `result_summary` 只保留最多 16 条工具状态，不保存结果正文或错误文本；不用于审计/计费。
- 清理策略目前是文档约定与手动操作，无自动保留天数、压缩归档或迁移工具；`STORE-01` 中“写失败后继续交互、旧超限日志迁移”仍待后续设计。