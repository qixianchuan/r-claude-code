# 96 · 同一问题内的 allow-always 审批记忆（PERM-03）

日期：2027-01-02 · 版本：0.3.55 · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](OPEN-ITEMS.md)。0.3.54 已在结果审计中为被拒绝调用写入封闭 `reason`（见 [95](95-result-denial-reason.md)）；本批补上交互六位确认里“本次问题内，同一条精确调用只问一次”的中间选项。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | 规则 `ask` 命中后，每次相同调用都要重新输入六位确认码 | 同一个命令、同一段编辑或同一个 MCP 调用在一个问题里重复出现时，用户必须重复输入并核对多次 |
| 2 | 交互审批只有“本次批准”与“拒绝”，没有作用域明确的“本问题内始终批准这条调用” | 用户若想少确认，只能改写规则文件扩大到整类调用，或临时关闭确认，权限范围反而变大 |
| 3 | 直接把批准结果提升为策略的 `Allow`、写回规则文件或跨会话保存 | 会越过规则策略、CLI 授权硬下限或连续拒绝守卫；也会把一次问题的意图变成长期信任 |
| 4 | 把“记住”做成按工具名或按模糊模式匹配 | 一次批准会顺带放行其它参数，甚至 `rm`/重定向等不同命令，权限范围超出用户看到的那次预览 |

## 二、行为

1. **确认输入多了一个可选后缀**。交互终端提示为 `Confirm <六位码> (type the number, add ! to allow for this question, Esc cancels): `；非交互（管道）提示为 `Confirm <六位码> (type the number to apply, add ! to allow this exact call for this question; anything else declines):`。输入精确的六位码后回车表示仅本次批准（`Choice::Once`）；六位码后紧跟 `!` 再回车表示本问题内允许这条精确调用（`Choice::Always`）。终端里 `!` 只在已经输入完整六位码后接受，其它键或 `!` 位置不对会使本轮答案判为无效。其它输入一律拒绝（`Declined`）；Esc / Ctrl+C 仍为取消（`Approval cancelled`）。非交互必须整行精确：`<token>\n` 或 `<token>!\n`（兼容 CRLF），多余空格、制表符或缺少换行都拒绝。
2. **“记住”只作用于当前用户问题**。`Registry` 新增内存集合 `remembered_approvals: Mutex<HashSet<String>>`；`main::ask` 每个用户问题新建一个注册表，只把可跨问题保留的连续拒绝计数 `denials` 与上一轮交换，`remembered_approvals` 不保留。因此下一问题、重新启动进程、`Registry` 新实例和只读子代理（`readonly_child`）都从空集合开始；本批不提供在当前问题中途撤销已记忆条目的入口。
3. **匹配的是精确调用**。记忆键由 `approval_key` 生成：`Mcp` 为 `Mcp:<工具名>:<原始 JSON 参数>`，其它工具为 `<工具名>:<wire_args JSON>`；不含自增调用 ID，不按工具名或模式通配。参数按实际发往工具/服务器的序列化形式比较：例如 `Shell` 的 `timeout_ms` 缺省与显式 `10000` 不同，`Subagent` 带不带 `description` 不同，`Edit` 的 `replace_all: false` 因序列化省略而与缺省相同。任何字段差异都会生成新的键，需要重新确认。
4. **只在 `Ask` 决策处使用记忆，且排在所有拒绝之后**。`precheck` 先执行既有审计、连续拒绝计数与策略拒绝检查；只有最终决策确为 `Ask` 时才查询集合：命中则审批方式记为 `remembered`，并提示 `approve_or_remember` 跳过输入；未命中则记为 `confirm` 并排队等待确认。`Deny`、CLI 未授权、重复拒绝封禁、预检审计失败等路径完全不会查询或写入该集合，记忆不能把任何策略决策改为 `Allow`。
5. **批准之后的调用**。`approve_or_remember(call, label)` 在集合命中时直接返回 `Ok`；否则调用 `approval::confirm(label)`：`Once` 返回 `Ok` 但不写入集合，`Always` 写入当前精确调用的键后返回 `Ok`，`Declined`/`Cancelled` 原样失败。首次选择 `Always` 的那一次，预检在用户作答前已按 `confirm` 入队，所以它的结果审计仍记 `approval:"confirm"`；同一问题内下一次键相同的调用，预检与结果都记 `approval:"remembered"`。`Once` 永远不入集合，下一次相同调用仍要确认。
6. **命中记忆仍显示预览，只跳过输入**。`Edit`/`Write`、`Shell`、`Subagent`、`Mcp` 的准备流程都先执行原有预览（差异/命令/子代理描述与 prompt/服务器工具参数），再走 `approve_or_remember`；因此跳过确认不会让用户失去这一次调用的可见性。`Registry::modify` 仍以 `plan.preview()` 展示差异，再 `approval` 判断，最后 `plan.commit(false)` 落盘并更新检查点/已读策略。`prepare_shell` / `prepare_subagent` / `prepare_mcp` 保持相同的预览格式与顺序。
7. **命令行直接审批仍是一回合一确认**。`rcc edit --apply` 的 `Plan::apply` 与 `rcc mcp` 的 `approve` 调用 `approval::confirm` 后忽略 `Choice`，不创建、不查询注册表记忆；本批不为 CLI 新增 `--yes`、持久的 allow-always 配置文件或环境变量。
8. **结果审计的 `approval` 新增封闭值 `remembered`**。`precheck` 仍只写 `decision:"ask"` 等预检字段；结果记录的 `approval` 可能为 `auto` / `confirm` / `remembered` / `none`。拒绝结果照旧 `approval:"none"` 并带既定 `reason`（如 `rule_deny`、`repeated_denial`）。不新增日志字段、不记录参数原文。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` | 通过，无格式差异 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过；实现期首轮曾因新单测中 `ask.clone()`/`denied.clone()` 触发 `unnecessary use of clone to create a slice from a reference`，改为 `std::slice::from_ref` 后通过 |
| `cargo test --locked` | 通过：**157 个单测 + 11 个离线集成**（0.3.54 为 154 + 11；新增 `approval.rs`、`editor.rs` 的输入解析单测与 `tools.rs` 的注册表记忆单测） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug 与 Release 各运行 **255** 项 Python 测试（12 个文件），`Ran 255 tests in 40.246s` / `42.413s`，均 `OK` |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 **11216/12001 = 93.46%**（门限 85%；0.3.54 为 11035/11812 = 93.42%），coverage 轮 Python `Ran 255 tests in 52.357s` |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.55`；`target/release/rcc.exe` **10,842,624 字节（10.34 MiB）**（0.3.54 为 10,813,440 字节 / 10.31 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses（版本头随 0.3.55 重新生成） |
| 链接检查 | checked 1565 local links/anchors in 204 files; broken: 0 |
| 修前失败样本 | 0.3.54 基线 `b6742bc` 分离工作树构建 debug 二进制运行新 e2e：`Ran 1 test in 2.029s`、`FAILED (failures=1)`、`AssertionError: 5 != 3`（`tests/rules.py:437`）；0.3.55 通过 |

## 四、为什么不是别的做法

- **用问题内注册表集合，而不是策略规则或持久配置**：用户在看到具体预览后选择“这个问题里别再问我同一条”，授权对象就是这一条调用，作用域就是当前问题的内存；写回规则文件会扩大到整类匹配、跨问题生效并留下持久文件，超出本次确认的意图。实现上也不需要新文件格式、迁移或用户教育成本。
- **每问题新建注册表、只交换 `denials`，而不是清空所有状态或复用注册表**：连续拒绝计数是既有跨问题安全机制，必须继续保留；审批记忆不是安全计数，若随注册表复用会变成“上一条问题允许过，这一条问题也自动放行”。只在 `main::ask` 的注册表工厂处不交换集合即可同时得到问题级作用域和最小改动。
- **精确序列化键，而不是工具名/前缀/正则**：用户批准的是预览中的这一条命令行、这一份差异或这一次子代理 prompt。按工具名或模式记忆会让同一工具的其它参数自动放行，权限反而比逐次确认更宽。键排除调用 ID 是为了让“完全相同”的重复调用命中；包含所有其它序列化参数则保证任何变化都要重新确认。
- **把记忆判断放在 `precheck` 的 `Ask` 分支，而不是在审批层缓存最终决定**：最终 `Allow` 可能来自规则、也可能来自策略变化；若绕过 `precheck` 直接记 `Allow`，会跳过 Deny 优先、CLI 硬下限、连续拒绝封禁与审计失败闭合。现在策略每次重新判定，记忆只决定“已经要问的这条，还问不问”；`auto` / `confirm` / `remembered` 三种来源仍然可区分。
- **在确认信息里用 `!` 后缀，而不是新增交互菜单或新 CLI 开关**：终端与管道两条既有确认路径都只需扩展同一个逐行解析器；`!` 的位置和整行内容仍受严格校验，默认行为不变（直接回车拒绝、精确码仅本次）。不引入新的命令模式，也不改变规则文件的 `allow` 语义。
- **拆出 `Plan::commit` 并让 CLI 继续忽略 `Choice`**：交互注册表需要“预览—确认/记忆—提交”三段，而 `rcc edit --apply` 的一次性命令行审批没有用户问题上下文。保留 `Plan::apply` 的外部语义可避免把问题内记忆误带入 CLI 文件编辑；`commit(false)` 复用原来的写入、检查点与权限更新逻辑，减少分叉。
- **新测试不直接向进程 stdin 写确认码（Rust 单测）**：直接用 `remember` + `precheck`/`batch` 验证精确键、拒绝优先、只读子代理清空与审计字段；完整交互提示、`!` 输入与跨问题重置由 Python Popen 端到端测试覆盖。这样 Rust 单测不依赖真实终端或阻塞输入，也能在非交互 CI 中稳定运行。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/approval.rs` | `Choice { Once, Always }`、`Answer { Once, Always, Declined, Cancelled }`、`parse_line`（精确码 / 码+`!` / 其它拒绝）、`confirm` 的六位码生成、TTY 与非 TTY 提示、非交互整行读取与错误映射；单测 `answer_lines_distinguish_once_always_and_declines` |
| `src/editor.rs` | `confirmation_answer` 判定 `Once` / `Always` / `Declined`；`confirm` 原始模式提示与输入约束（数字、完整码后的 `!`、退格、Esc/Ctrl+C、无效键）；单测 `confirmation_distinguishes_once_always_and_invalid` |
| `src/edit.rs` | `Plan::apply` 仍以 `let _ = approval::confirm(...)` 执行一次性 CLI 确认；新增 `Plan::commit(restore: bool)` 承载确认后的写入/检查点逻辑，供注册表工具路径调用 |
| `src/mcp/mod.rs` | CLI 的 `approve` 把 `approval::confirm` 的结果映射为 `()`，保持 CLI 一次性审批 |
| `src/tools.rs` | `approval_key`（`Mcp:<name>:<arguments>` 或 `<Kind>:<wire_args>`，排除调用 ID）；`Registry.remembered_approvals`；`remembered`、`remember`、`approve_or_remember`；`precheck` 的 `remembered`/`confirm` 审批方式；`modify`、`prepare_shell`、`prepare_subagent`、`prepare_mcp` 先预览再走记忆/确认；`readonly_child` 以 `Default::default()` 初始化空集合；单测 `remembered_approvals_are_exact_per_registry_and_never_override_policy` |
| `src/permissions.rs` | `registry` 工厂、`Registry` 结构与权限边界不变，仅初始化新增集合字段为默认空集合 |
| `src/main.rs` | `ask` 每个用户问题新建 `Registry`，只交换 `denials`，不交换 `remembered_approvals`（问题级生命周期来源） |
| `tests/rules.py` | 新增 `test_remembered_approval_is_exact_and_scoped_to_one_question`：5 次调用（`echo ask` Always、同调用命中记忆、`echo ask other` Once、同调用再次询问、`echo ask` 再次命中），断言 3 次提示、5 条工具结果与 10 条审计记录及 `confirm/remembered` 序列 |

## 六、验收条件

- 精确六位码后回车只批准本次：同一问题内下一条完全相同的 `Ask` 调用仍要确认。
- 六位码加 `!` 后回车：同一问题内下一条完全相同、且最终策略决策仍为 `Ask` 的调用不再提示输入，但每次预览仍照常输出；不同命令、不同 `timeout_ms`、不同 `Subagent` description 或不同 `Mcp` 参数都会重新确认。
- 记忆只对 `Ask` 生效：规则 `Deny`、CLI 未授权、连续拒绝封禁与审计失败的结果、状态、原因与计数不变；`Deny` 即使先被 `remember` 写入也不能执行。
- 新用户问题、新 `Registry`、只读子代理和重启进程都不继承上一条记忆；`readonly_child().remembered_approvals` 为空。
- 结果审计中首次 `Always` 调用记 `approval:"confirm"`，后续命中记 `approval:"remembered"`，`Once` 永不导致 `remembered`；`precheck` 记录的 `decision` 仍为 `ask`，拒绝结果仍为 `approval:"none"` 且带原有 `reason`。
- 非交互输入除精确 `<token>\n` / `<token>!\n` 外全部拒绝（含空格/制表符/无换行）；终端 Esc/Ctrl+C 取消，无效键或错位 `!` 拒绝；提示文本与行为在两条路径一致且不改变原有默认拒绝语义。
- 全量门禁通过：Rust 157 + 11、Python 255、合计 **423** 项测试；LLVM 行覆盖 **93.46%**；Release `rcc 0.3.55`；第三方许可证清单与链接检查通过。

## 七、已知边界

- 记忆仅存在于当前进程当前用户问题的 `Registry` 内存中，不落盘、不进会话文件、不跨问题、不跨进程，也不写入规则文件；下一条用户问题或进程退出即清空。需要持久白名单时仍需显式规则文件或 CLI 授权，本批不提供持久化信任。
- 匹配是序列化参数的精确字符串相等，不做语义归一化：同一命令调换参数顺序、空白差异、`timeout_ms` 缺省与显式相同数值、`Subagent` 的 description 文案变化、`Edit` 的 `replace_all` 显式 false 与省略（二者序列化相同故命中）等，都可能重新询问或意外命中；用户应按预览确认。
- 没有“本问题内始终拒绝”记忆、没有撤销已记忆条目的命令或 UI；拒绝仅影响当次结果，已记住的条目仍在当前问题内有效，直到问题结束。需要撤销只能结束当前问题/重启进程。
- 跳过确认不等于跳过策略：规则或 CLI 授权在预检阶段拒绝时，已存在的记忆不会放行；但规则文件在同一问题内不要求热重载，若用户运行期间外部修改规则文件，不会触发重新读取。
- 终端原始模式下的真实键盘交互路径仅由 `confirmation_answer` 的单元测试和既有终端测试覆盖，没有伪终端端到端交互测试；管道路径的提示、`!` 解析、记忆与审计由 `tests/rules.py` 端到端覆盖。`readonly_child` 不继承记忆也未直接做执行级测试，仅由单元断言确认集合为空。
- CLI `rcc edit --apply` 与 `rcc mcp` 直接审批仍每次确认，不接受 `!` 语义；本批不新增依赖、CLI 参数、环境变量或配置项。`remembered` 是结果审计的新封闭字面量，旧日志消费者应忽略未知值或按 `confirm` 兼容处理。
