# 30 · Hooks v0 复核（`0.2.5`）

日期：2026-12-30 · 基线：`1aa8af9`（`0.2.4`） · 目标：`0.2.5` · 对应需求：[26 · Hooks v0](../26-hooks-v0.md)、[21 · 第 4 轮 D4.2](../21-harness-5-rounds.md)

## 改前 review（设计与风险清单）

1. **信任边界**：hooks 命令等价于项目脚本，必须显式 `--trust-hooks DIR` 才读取 `DIR/.rcc/hooks.json`；不能像 `RCC.md` 那样默认启用。配置必须严格 JSON、≤16 KiB、`deny_unknown_fields`；`.rcc` 与文件拒绝链接；缺失/损坏配置直接 exit 2，不带半加载配置运行。
2. **执行上限**：复用 `shell::run` 的超时/取消/进程树清理与每流 32 KiB 排空；只额外增加按子进程注入环境变量的 `run_with_env`，不改 `run` 既有语义；hook 超时固定 5 s。
3. **失败关闭**：`PreToolUse` 与 `Stop` 的失败必须可预期且可测：非零退出、超时、启动失败、截断、非法 JSON、缺少/非法 decision 全部视为阻断；`PostToolUse` 只能告警不能改变结果。
4. **批次一致性**：`PreToolUse` 必须在任何工具副作用/审批之前运行；v0 采用“任一调用阻断/失败即整批不执行”的保守策略，避免同批其它调用在 hook 层异常时继续执行；被阻断调用返回 `Hook blocked: <reason>`，其余调用明确标 `batch skipped`。
5. **Stop 语义与兼容性**：`Stop` 阻断需要用内部 meta 消息驱动模型继续，但 `Message` 原本只有 User/Answer/Batch/AnnotatedBatch；新增 `Message::Meta` 需覆盖 provider / anthropic / main / repl 全部匹配点，且不能污染会话 `Pair` 或把 meta 当最终答案输出；循环受既有 8 轮预算约束，避免无限重试。
6. **信任撤销**：`chat` 的 `--trust-hooks` 必须与 `--trust-skills` 同属会话级信任，`/clear`、成功 `/model` 切换、`/resume` 重置 `Scope` 时撤销；不能与 `--resume` 同用；`-p` 下通过 `permissions::registry` 装载并让非法配置直接失败。
7. **测试**：Rust 覆盖配置校验、Pre/Post/Stop 分支与超时 fail-closed；Python 端到端覆盖显式信任（无开关不生效）、Pre 阻断整批不执行、Post 仅告警、Stop 阻断后继续、无效配置与重复参数。

## 改后 review（发现与修复）

1. **编译问题（已修复）**：`main.rs` 在 hooks 集成处调用 `call.kind().name()`，但缺少 `use tools::Tool;`，编译报 E0599；补 trait 导入后通过。无行为风险。
2. **Clippy 严格检查（已修复）**：`hooks.rs` 两处 `match run_entry { Ok(o)=>o, Err(e)=>return Err(e) }` 被 `clippy::question_mark` 拒绝；改为 `?` 后 `cargo clippy --all-targets -- -D warnings` 通过。
3. **单测配置问题（已修复，非产品缺陷）**：`pre_blocks_allows_and_fails_closed` 一度把 `"*"` 条目也放进测试配置，导致 `Read` 同时命中 allow 与通配 block；把通配条目改为 `Shell` 专测环境变量注入后通过，产品匹配逻辑不变。
4. **测试组织问题（已修复，非产品缺陷）**：`tests/hooks.py` 起初继承 `session.Session`，连带重复执行 30 条会话测试；改为 `session.Session.setUp(self)` + 独立 `cli` 委托的既有测试模式，模块稳定为 8 条。
5. **Post 输出可见性（已修复）**：初版 Post 只解析 `warning` 字段，`{"decision":"block","reason":"..."}` 会被静默忽略；改为 `warning.or(reason)` 作为告警文本，保持“只告警不阻断”，并重新跑通测试。
6. **剩余非阻塞边界（已写入 [HOOK-01](../OPEN-ITEMS.md) 与文档）**：
   - Pre/Post hook 同步执行（最多 16×5 s），Ctrl+C 要等当前 hook 结束/超时才被顶层捕获；Stop hook 已包在 `interruptible` 中可立即取消。
   - 事件数据通过环境变量传 JSON 并截断到 1024 字符，不写 stdin，不支持改写工具输入、异步 hooks 或自定义超时。
   - `PreToolUse` 整批失败关闭会连同批内其它只读调用一起跳过（保守取舍，已在测试中固定）。
   - Windows 已实测；Linux/macOS 继承 Shell v0 未验收边界。

## 验证记录

| 项目 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --offline --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --offline --locked` | Rust 55 单测（新增 5 项 hooks）+ 11 离线集成 = 66 通过 |
| Python | 159 项通过（原 151 + `tests/hooks.py` 8 项）；`scripts/verify.py` Rebuild debug + release 后各 159 通过 |
| 覆盖率 | LLVM 行覆盖 4749/5209 = 91.17%（`scripts/coverage.py` gate 85% 通过） |
| Release | `rcc --version` = `0.2.5`；体积 9.30 MB |
| 兼容性 | `Message::Meta` 不进入会话保存；`run` 旧入口不变；既有 151 项 Python 与 Rust 测试通过 |

**结论**：无阻塞问题，可以提交推送。后续能力（输入改写/异步/更多事件/总时长上限）留待 HOOK-01 或下一阶段。