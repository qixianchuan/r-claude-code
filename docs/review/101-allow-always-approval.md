# 101 · 同一问题内 allow-always 审批记忆复核

日期：2027-01-02 · 版本：`0.3.55` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md) · 设计稿：[96 · 同一问题内的 allow-always 审批记忆](../96-allow-always-approval.md)

## 一、范围

- 目标：在交互六位确认中增加“本问题内只对这条精确调用始终批准”的可选后缀 `!`：首次选择后记住该精确调用，当前用户问题内相同键的 `Ask` 调用跳过确认但仍显示预览；`Once` 不记住；记忆不跨问题、不跨进程、不写规则文件，也不改变任何策略的 `Allow / Ask / Deny` 判定与拒绝计数。
- 基线：`master` `b6742bc`（`0.3.54`）；开发分支 `feat/0.3.55`。
- 生产改动：`src/approval.rs`（`Choice`、`Answer`、`parse_line`、`confirm`）、`src/editor.rs`（`confirmation_answer`、`confirm`）、`src/edit.rs`（`Plan::apply` 保持一次性；拆出 `Plan::commit`）、`src/mcp/mod.rs`（CLI `approve` 忽略 `Choice`）、`src/tools.rs`（`approval_key`、`Registry.remembered_approvals`、`remembered`、`remember`、`approve_or_remember`、`precheck`、`modify`、`prepare_shell`、`readonly_child`、`prepare_subagent`、`prepare_mcp`）、`src/permissions.rs`（注册表初始化空集合）、`src/main.rs`（问题级注册表生命周期注释说明）；版本文件 `Cargo.toml` / `Cargo.lock` 升至 `0.3.55`；`THIRD-PARTY.md` 头行重新生成。
- 测试改动：`src/approval.rs` 新增 1 个输入解析单测、`src/editor.rs` 新增 1 个终端判定单测、`src/tools.rs` 新增 1 个注册表记忆单测；`tests/rules.py` 新增 1 个端到端用例（`test_remembered_approval_is_exact_and_scoped_to_one_question`）。
- 文档改动：新增 `docs/96-allow-always-approval.md` 与本复核；同步 `docs/23`、`docs/29`、`docs/30`、`docs/31`、`docs/33`、`docs/35`、`docs/55`、`docs/56`、`docs/62`、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md`。
- 本批规模：Rust 单测 154 → **157**（+3）+ 离线集成 11，Python 254 → **255**（+1，12 个文件），合计 419 → **423**。

## 二、修前失败样本

在 `0.3.55` 代码合入前，用 `0.3.54` 基线 `b6742bc` 创建干净的分离工作树与独立 `CARGO_TARGET_DIR` 构建 debug `rcc`，运行新增 e2e `Rules.test_remembered_approval_is_exact_and_scoped_to_one_question`：

- 结果：`Ran 1 test in 2.029s`，`FAILED (failures=1)`。
- 错误：`AssertionError: 5 != 3`，发生在 `tests/rules.py:437` 的 `self.assertEqual((log + err).count(b'Confirm '), 3, log + err)`。
- 现象：`0.3.54` 的旧提示为 `Confirm 166749 (type the number to apply; anything else declines):`，五次 `Ask` 调用全部弹出确认（测试为五次提示都记录了编号）；旧解析器只把精确六位码视为批准，带 `!` 的第一行不会成为 `Always` 记忆，也没有 `remembered` 的审批方式审计值。同一用例在 `0.3.55` 代码上通过。

渲染后样本：`AssertionError: 5 != 3`（`tests/rules.py:437`）。

## 三、风险与决策

1. **记忆不提升为策略 `Allow`**：`precheck` 先做审计、连续拒绝与策略拒绝检查，只有最终决策确定为 `Ask` 时才查询 `remembered_approvals`；`Deny`、CLI 未授权、连续三次拒绝封禁、预检审计失败都直接拒绝，既不查询也不写入。`approve_or_remember` 只在工具准备阶段跳过确认输入，不修改 `Policy`，因此不会绕过安全边界。单测直接向注册表写入被拒绝调用的 key，仍验证 `Outcome::Failed("Tool denied")` 且审计 `reason=rule_deny`。
2. **记忆键使用精确序列化参数且排除调用 ID**：`approval_key` 对 `Mcp` 生成 `Mcp:<name>:<arguments>`，其它工具生成 `<Kind>:<wire_args>`。排除随机/递增的调用 ID 才能让同问题内的完全重复调用命中；包含全部其它参数才能避免把一次批准扩大到不同命令或不同文件。`Shell.timeout_ms` 缺省时序列化省略，显式 `Some(10000)` 则进入键，因此二者是不同调用；`Subagent` 的 `description`、`Mcp` 原始参数同样参与比较。`Edit.replace_all=false` 在 `wire_args` 中省略，与缺省等价。
3. **问题级生命周期落在 `main::ask` 的注册表工厂**：每个用户问题新建 `Registry`；`ask` 只交换跨问题连续拒绝计数 `denials`，不交换 `remembered_approvals`，所以审批记忆天然随问题结束清空。`readonly_child` 显式以 `Default::default()` 建空集合，子代理不会继承父记忆；单元测试用同选项新建注册表验证未继承，避免调用真实 stdin。`permissions::registry` 与 `readonly_child` 的初始化保持显式，便于审查新增字段是否有意共享。
4. **严格输入语法与默认拒绝不变**：非 TTY 的 `parse_line` 要求整行以 LF 结尾（剥掉一个可选的 CR），内容必须是精确 `token`（`Once`）或 `token!`（`Always`）；多空格、制表符、缺换行、其它文本一律 `Declined`，`!` 只允许出现在完整六位码之后。TTY 的 `confirmation_answer` 同样只接受精确码或码后 `!`，编辑时仅允许数字与完整码位置的 `!`；无效键/粘贴会置 `invalid`，Esc/Ctrl+C 仍为 `Cancelled`。两条路径共用 `approval::Answer`，不会一边接受一边拒绝。
5. **首次 `Always` 的审计仍为 `confirm`**：`precheck` 在用户作答前已按 `confirm` 入队，随后 `approve_or_remember` 才写入记忆；所以第一次的结果记录是 `confirm`，同问题内后续同键调用才是 `remembered`。这是有意的：审批方式记录“这条调用实际经过了哪种确认”，首次确实经过确认；同时 `precheck.pending_approval` 的 FIFO 顺序不乱。`Once` 不写入集合，下一条相同调用必须再次确认。
6. **预览永不跳过**：四个准备入口与 `Registry::modify` 都先执行原有预览，再走记忆/确认；记忆命中只跳过输入，不会隐藏命令、diff、子代理 prompt/description 或 MCP 参数。修改工具把确认后的提交逻辑从 `Plan::apply` 拆出为 `Plan::commit(restore)`，`modify` 调用 `commit(false)` 保持“不恢复已备份文件”的原语义，检查点和已读/已写规则更新仍在提交路径内。
7. **CLI 直接审批保持一次性**：`rcc edit --apply` 仍通过 `Plan::apply` 调用一次 `approval::confirm` 并忽略 `Choice`；`rcc mcp` 的 `approve` 也把 `Choice` 映射为 `()`。命令行没有“当前用户问题”上下文，复用记忆容易变成跨调用永久授权；本批不新增 `--yes`、配置项或环境变量。
8. **测试避免阻塞 stdin**：Rust 单测只调用 `remember`、`precheck`、`batch` 和注册表构造，绝不在非交互测试中调用 `approval::confirm`；完整交互（真实管道提示、`token!` / `token` 写入、跳过提示、跨调用与审计顺序）由 Python `Popen` + 15 秒看门狗覆盖。这样既验证端到端行为，也不依赖终端。

## 四、实现期修正

- **Clippy 失败并修正**：首次全量门禁中 `cargo clippy --locked --all-targets -- -D warnings` 以 101 退出，错误为 `unnecessary use of clone to create a slice from a reference`，位置是新单测中 `registry.batch(&[ask.clone()], &stop)` 与 `registry.batch(&[denied.clone()], &stop)`。改为 `std::slice::from_ref(&ask)` / `std::slice::from_ref(&denied)` 后通过；`scripts/verify.py` 的 clippy 阶段也随之恢复，随后重跑全部六项门禁。
- **生产代码无需修正**：新增输入解析、注册表记忆、工具准备路径和 CLI 分支在专项运行中直接通过；端到端用例第一次在 `0.3.55` 上运行即得到 3 次提示与预期审计序列，无行为缺口需要回改。相对 `0.3.54` 的失败仅来自旧版未实现本功能（见“修前失败样本”），不是修后回归。
- **生成文件与清理**：`THIRD-PARTY.md` 用 `python scripts/third_party.py` 重新生成并通过 `--check`；红灯用独立工作树与独立目标目录已删除，日志保存在主工作树 `target/red055-test.log` / `target/red055-build.log`（未入库），主工作树未混入基线构建产物。

## 五、结果

| 检查 | 结果 |
|---|---|
| `cargo fmt --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：157 单测 + 11 离线集成 = **168** |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 255 tests in 40.246s`、Release `Ran 255 tests in 42.413s`，均 `OK`；Rust 门禁与 12 文件 Python 全通过 |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；**11216/12001 = 93.46%**（门限 85.0%；0.3.54 为 11035/11812 = 93.42%，+181 覆盖行 / +189 可计行）；coverage 轮 Python `Ran 255 tests in 52.357s` `OK` |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` = `rcc 0.3.55`；`rcc.exe` **10,842,624 字节（10.34 MiB）**（0.3.54 10,813,440 字节 / 10.31 MiB，+29,184 字节） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses |
| 链接检查 | checked 1565 local links/anchors in 204 files; broken: 0 |
| 修前失败样本 | `Ran 1 test in 2.029s`，`FAILED (failures=1)`，`AssertionError: 5 != 3`（`tests/rules.py:437`）；0.3.55 通过 |
| 本批测试账 | Rust 157 + 11 + Python 255 = **423**（0.3.54 为 419） |

## 六、未实测与边界

- 终端原始模式的真实键盘交互（逐键数字、完整码后输入 `!`、退格、无效键/Paste 置无效、Esc/Ctrl+C）只由 `src/editor.rs` 的 `confirmation_distinguishes_once_always_and_invalid` 单测与既有编辑器状态机测试覆盖，未在伪终端/真实控制台跑端到端；管道端到端覆盖了非 TTY 提示、`token!` / `token` 整行、跳过确认与审计。两条路径的判定函数由 `approval::Answer` 统一，但按键级行为仍有平台终端差异风险。
- 未用真实模型验证；全部端到端使用回环合成模型服务与脚本化工具调用，符合本仓库离线验收口径。Linux/macOS 未在本地复跑，仅依赖跨平台 Rust 代码与 CI 配置；本批结论限定为 Windows 11 x86_64 MSVC 本地实测。
- 记忆只在当前问题的 `Registry` 内存中：新问题、进程退出、子代理和新注册表清空；不跨问题、不跨进程、不进会话文件、不写规则；没有撤销当前问题内已记住条目的命令或 UI，也没有 always-deny 记忆。需要长期白名单时只能使用规则文件或 CLI 授权。
- 键是序列化参数的精确字符串，不做语义归一化：同一命令的不同空格/参数顺序、`Shell.timeout_ms` 缺省与显式相同数值、`Subagent.description` 不同文案或出现/缺省、`Mcp` 参数顺序或空白，都会重新确认；反之如果参数序列化完全相同（例如 `Edit.replace_all` 省略与显式 `false`），会被视为同一条调用。用户仍应以每次显示的预览为准。
- `remembered` 是结果审计的新封闭字面量：旧日志消费者若严格枚举 `approval` 需更新，忽略未知值或按 `confirm` 兼容可继续读取；预检记录没有 `approval` 字段，只有结果记录出现该值。首次 `Always` 记 `confirm`，不要把它误读成没有记住——记忆从该次批准完成后生效。
- `Ask` 规则只允许 `Edit`/`Write`/`Shell`/`Mcp`/`Subagent`，只读工具不进入交互确认；这些路径的记忆命中与跳过提示已由单测和端到端覆盖，但每种工具的每一种参数变更组合未穷举，仅验证了精确命令、超时、description 与基础规则拒绝。
- 记忆生命周期由 `main::ask` 每个用户问题新建注册表决定：下一问题必然从空集合开始，`rcc chat` 的 `/clear`、模型切换、恢复会话之间不会把上一个问题的记忆带入下一问题；本批未单独为这些会话级命令写端到端用例，仅用同选项新建注册表验证不继承。
