# 88 · Subagent 规则的 `ask` 审批（PERM-03）

日期：2027-01-02 · 版本：`0.3.47` · 平台：Windows 11 x86_64 MSVC（本地实测）

> 后续变更：`0.3.60` 起 `Read` 规则也支持 `ask`（读取前打印 `READ <path>` 并六位确认，见 [101](101-read-ask-rules.md)）；`Glob`/`Grep`/`Skill` 仍拒绝。本文保留 `0.3.47` 快照。

对应需求：[OPEN-ITEMS · PERM-03](OPEN-ITEMS.md)（“`ask` 仅支持 Edit/Write/Shell/Mcp”的剩余边界）。本批把 `ask` 扩展到 `Subagent`：规则把子代理调用判为 `Ask` 时，在子代理启动前打印有界的 prompt 预览并要求六位确认；`--allow-subagent` 默认的 `Allow` 行为与输出完全不变，当时 `Read`/`Glob`/`Grep`/`Skill` 仍不支持 `ask`。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `0.3.46` 的规则解析只允许 `Edit`/`Write`/`Shell`/`Mcp` 使用 `ask`，`Subagent` 写 `ask` 在加载时报 `Ask is only supported for Edit, Write, Shell and Mcp rules` | `Subagent` 是会产生额外模型请求与 token 消耗的副作用工具，却只能整类 `--allow-subagent` 自动放行或整类 `deny`，无法对某类 prompt 要求逐次确认 |
| 2 | `--allow-subagent` 默认映射为 `Allow`，不显示预览也不询问 | 用户若只想让特定子任务（例如含外部文本的 prompt）经确认后运行，`allow`/`deny` 两条路都不能把决定权交回终端 |
| 3 | `Subagent` 的 prompt 可含换行、控制字符、双向控制符且长度不受规则匹配限制 | 直接打印原文会破坏终端排版或伪造输出；无上限预览会淹没屏幕 |
| 4 | 审批若绕过 `precheck` 或只放在 `subagent::run` 内，决策与审计可能不一致 | 拒绝必须不启动子代理、把失败结果交回外层模型继续，而不是终止整个问题；取消与审计 `approval`/`status` 口径也要与既有工具一致 |
| 5 | `0.3.46` 没有 `Subagent` `ask` 的单测与 e2e | 预览、六位确认、批准后真实子请求、拒绝后零子请求等行为没有回归锁定 |

## 二、行为

1. 规则解析允许 `Kind::Subagent` 使用 `ask`；错误文案改为 `Ask is only supported for Edit, Write, Shell, Mcp and Subagent rules`。`Read`/`Glob`/`Grep`/`Skill` 写 `ask` 仍在加载时拒绝。
2. `Subagent` 的目标仍是 prompt 文本（glob 匹配），规则合并仍为 Deny > Ask > Allow、CLI 授权是硬下限。传了 `--allow-subagent` 时：无命中规则或命中 `allow` → `Allow`；命中 `ask` → `Ask`；命中 `deny` → `Deny`。未传 `--allow-subagent` 时基础决策为 `Deny`，`ask`/`allow` 规则不能打开它。
3. 执行分支先取 `registry.decision_call(call)`，再 `precheck(call)`，随后调用 `registry.prepare_subagent(calls, decision != Decision::Allow)`。`prepare_subagent` 要求恰为单个 `Subagent` 调用（否则 `Submit Subagent alone`）；`Allow` 时直接返回 `Ok(())`，不打印任何新输出、不询问，既有默认行为完全不变。
4. `Ask` 时构造预览：先把 `\n`/`\r` 替换为空格，再经 `edit::visible` 转义控制字符与双向控制符；按字符数截断到前 512 个字符，超出时追加 `... (N bytes)`，其中 `N` 是原 prompt 的 UTF-8 字节数。stderr 打印两行 `SUBAGENT` 与 `prompt {shown}`。
5. 复用 `approval::confirm(&format!("subagent:{prompt}"))`：六位确认码由**完整原 prompt** 派生，不影响规则匹配与预览截断；TTY 走既有 `editor::confirm`，非 TTY 打印 `Confirm NNNNNN (...)` 并从 stdin 读一行，必须精确等于六位数字才批准。错误输入、其它内容或 EOF 均为 `Declined`；增强终端中 ESC / Ctrl+C 返回 `Approval cancelled`。
6. 批准后照旧 `readonly_child()` + `subagent::run(...)`；拒绝得到 `Outcome::Failed("Declined")`，不启动子代理、不发出任何子请求，外层模型收到失败结果后继续下一轮；取消得到 `Outcome::Cancelled`。所有路径最终都经 `registry.finish(call, &outcome)` 写结果审计。`precheck`/`finish` 的审计字段与 `approval=confirm` 口径不变，不新增字段。
7. 子代理的只读子注册表不变：`readonly_child()` 只保留 `Read`/`Glob`/`Grep` 的 Allow 基线与对应目标规则，`Subagent`、`Mcp`、`Skill` 在子代理内仍为 `Deny`；父层 `ask` 规则不授予任何额外权限，也不改变递归限制。
8. `USAGE` 的 `--allow-subagent` 行补充“单独传参不询问；`Subagent` `ask` 规则会在子代理启动前预览 prompt 并要求六位确认”；`--rules` 行同步 `Ask` 覆盖 `Edit/Write/Shell/Mcp/Subagent`（`Read`/`Glob`/`Grep`/`Skill` 仍拒绝）。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo test --locked` | 142 个单测 + 11 个离线集成全部通过（0.3.46 为 141 + 11） |
| `python scripts/verify.py` | Python 12 个文件 243 项（`subagent` 6 → 7，较 0.3.46 的 242 增加 1 条 e2e）；Debug 与 Release 两轮均 `Ran 243 tests ... OK`（31.663s / 31.458s），`VERIFY_EXIT=0` |
| `python scripts/coverage.py` | 门禁通过：`10259/11022 lines; required 85.0%`（93.08%；0.3.46 为 10214/10965 = 93.15%），`COVERAGE_EXIT=0` |
| Release | `rcc --version` 输出 `rcc 0.3.47`；`target/release/rcc.exe` 10,855,936 字节（10.35 MiB） |
| Rust 单测 `subagent_ask_rules_match_prompts_without_changing_the_child` | 规则 `Subagent` + `summarize *` + `ask`，参数 `--root`/`--share-project`/`--allow-subagent`/`--rules`：`summarize a.txt` 得 `Decision::Ask`；`other task` 得 `Decision::Allow`；`readonly_child().decision_call(...)` 同一子代理调用得 `Decision::Deny` |
| e2e `tests/subagent.py::test_subagent_ask_rule_requires_confirmation` | 非 TTY Popen：stderr 先出现 `SUBAGENT` 与 `summarize a.txt` 再出现 `Confirm NNNNNN`；输入正确六位码后退出码 0、stdout `outer final`、共 3 个请求（外层 → 内层 → 外层），内层请求 `messages == [{"role":"user","content":"summarize a.txt"}]`；输入 `no` 后退出码 0、stdout `outer final`、共 2 个请求（无子请求），第二个外层请求的 `messages` 序列化后含 `Declined` |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.47`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined |

## 四、为什么不是别的做法

- **只把 `ask` 扩到 `Subagent`**：`Subagent` 会发起额外模型请求并消耗父会话用量，逐次确认有明确收益；`Read`/`Glob`/`Grep`/`Skill` 在只读并行批中执行，引入同步确认会改变并发与取消架构，超出本批，继续拒绝它们的 `ask`。
- **把审批放在主执行分支而不是 `subagent::run` 内**：分支已经持有 `precheck` 的最终决策与 `finish` 的结果审计，和 `MCP`/`Shell` 的 `prepare_*` 形态一致；`subagent::run` 只负责子代理循环，拒绝时根本不进入它，也不会污染子用量统计。
- **复用 `approval::confirm` 与完整 prompt 标签**：与 Edit/Write/Shell/Mcp 共用同一六位码、TTY/非 TTY 分支和取消/拒绝返回，不引入第二套确认机制；码绑定完整 prompt，避免两个仅前缀不同的 prompt 共享确认。
- **有界且转义的预览**：终端安全与可读性优先；截断、转义、原字节数提示都让用户知道显示的不是全部，处理方式与 `Mcp` 的参数预览一致。
- **拒绝交回模型而不是终止会话**：与既有审批拒绝语义一致，模型可改写方案继续；若拒绝直接退出，外层对话无法从一次误选的子任务中恢复。
- **默认 `Allow` 保持零额外输出与零询问**：`--allow-subagent` 的既有脚本与用户行为不变；只有显式 `ask` 规则才付出确认成本。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/permissions.rs:438` | `ask` 校验允许 `Kind::Subagent`，错误串更新为 `Ask is only supported for Edit, Write, Shell, Mcp and Subagent rules` |
| `src/permissions.rs:2060` | 单测 `subagent_ask_rules_match_prompts_without_changing_the_child`：Ask/Allow 匹配与只读子注册表仍 Deny |
| `src/tools.rs:587` | `pub fn prepare_subagent(&self, calls: &[Call], approve: bool) -> Result<(), &'static str>`：单调用校验、Allow 早退、转义/512 字符截断预览、`SUBAGENT` 与 `prompt` 两行、`approval::confirm("subagent:{prompt}")` |
| `src/main.rs:318` | Subagent 分支：`decision_call` → `precheck` → `prepare_subagent(calls, decision != Allow)`；`CANCELLED` → `Outcome::Cancelled`，其它 `Err`（含 `Declined`）→ `Outcome::Failed`，`Ok` → `readonly_child` + `subagent::run`，末尾 `finish` |
| `src/main.rs:457`、`src/main.rs:459` | `USAGE` 的 `--allow-subagent` 与 `--rules` 行补充 `Subagent` `ask` 的预览、确认与仍不支持的工具 |
| `tests/subagent.py:142` | e2e `test_subagent_ask_rule_requires_confirmation`：预览/确认捕获，批准走完整三层请求，拒绝零子请求且在模型结果中出现 `Declined` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.46` → `0.3.47`；`THIRD-PARTY.md` 头行同步 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；单测 142、离线集成 11。
- `python scripts/verify.py` 退出 0：Python 全部 12 个文件 243 项，Debug 与 Release 两轮均通过。
- `python scripts/coverage.py` 通过门禁（85%），本批结果为 10259/11022 = 93.08%。
- `Subagent` 的 `ask` 规则通过加载校验；`Read`/`Glob`/`Grep`/`Skill` 的 `ask` 仍被拒绝；Deny > Ask > Allow 与 CLI 硬下限不变。
- 默认 `--allow-subagent`（`Allow`）不打印预览、不询问、不改变输出；`Ask` 命中时先打印有界、转义后的 prompt 预览再要求六位确认。
- 正确六位码才启动子代理并完成外层回答；拒绝返回 `Declined` 且零子请求；取消映射 `Outcome::Cancelled`；只读子注册表中的 `Subagent` 仍为 `Deny`。

## 七、已知边界

- `ask` 仅支持 `Edit`/`Write`/`Shell`/`Mcp`/`Subagent`；`Read`/`Glob`/`Grep`/`Skill` 继续拒绝 `ask`，只读工具仍不逐次询问。
- 规则只按 prompt 文本做 glob，不解析子任务语义；确认针对**一次 `Subagent` 调用**，不是对子代理内部四次模型请求或工具逐个确认。
- 预览最多显示 512 个字符并追加原 prompt 字节数；超出部分的文本不在终端显示，但六位码仍绑定完整 prompt。显式或默认 `Allow` 不展示预览也不询问。
- 非 TTY 确认是阻塞 stdin 读取；审批期间到达的 Ctrl+C 锁存到下一个 await 生效属于 `0.3.41` 记录的全局取消边界，本批未对 `Subagent` 单独探测该窗口。
- 新增 e2e 只覆盖非 TTY 确认；TTY 的 `editor::confirm` 路径复用既有审批实现，本批未新增专门的 TTY 用例。
- 仅在 Windows 11 x86_64 MSVC 本地实测；Unix 依赖同一份 Rust 单元测试与跨平台 Python 套件，本机未原生运行。
