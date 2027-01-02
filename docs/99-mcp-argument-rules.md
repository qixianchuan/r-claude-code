# 99 · Mcp 规则按参数约束（PERM-03）

日期：2027-01-02 · 版本：`0.3.58` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](OPEN-ITEMS.md)。规则文件（见 [29](29-permission-rules.md)、[30](30-permission-path-filter.md)、[31](31-project-rules.md)、[33](33-user-rules.md)）此前对 `Mcp` 只能匹配完整工具名 `mcp__server__tool`，不区分参数：允许某工具等于自动批准该工具的所有参数，想只放行特定参数只能退回逐次六位确认。本批给 `Mcp` 规则增加可选 `arguments` 对象（参数名 → glob），只有工具名与全部参数约束同时命中的调用才算规则命中。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `{"tool":"Mcp","match":"mcp__demo__echo","decision":"allow"}` 对 `echo` 的任何 `text` 都跳过六位确认 | 想自动放行 `text: hello*`、同时把 `text: *secret*` 交给 `deny` 或逐次确认，只能二选一：整个工具放行，或整个工具逐次确认 |
| 2 | `deny` 同样只看工具名 | 无法用规则阻断「同一工具的危险参数」（例如带 `confirm: true` 的删除类调用），只能整体禁用该工具 |
| 3 | 文档把「Mcp 只匹配工具名不匹配参数」列为已知边界 | 用户只能把参数约束写进 prompt 或 Hooks；没有启动期严格校验、带来源审计与优先级合并的声明式入口 |

## 二、行为

1. **规则新增可选 `arguments` 字段（仅 `Mcp`）**。`{"tool":"Mcp","match":"mcp__demo__echo","decision":"allow","arguments":{"text":"hello*"}}`：`arguments` 是 JSON 对象，键为参数名、值为 glob；省略或 `{}` 等价于 0.3.57 的纯工具名规则。非 `Mcp` 规则带非空 `arguments` 在加载时报 `arguments is only supported for Mcp rules`。
2. **严格校验，非法即启动失败**。`arguments` 的值必须是字符串（数字/布尔等非字符串值报 `Invalid rules file`）；1..8 个约束（超出报 `arguments supports 1..8 constraints`）；参数名非空、≤64 字节、无 NUL（否则 `Invalid argument name in rules file`）；glob 非空、≤512 字节、无 NUL（否则 `Invalid match pattern in rules file`）且可编译（否则 `Invalid glob in rules file`）。与其它规则错误一样在联网前退出码 2。
3. **匹配语义：标量文本 glob**。参数值取自 rcc 解析后的规范化 JSON 对象：字符串按原文、数字与布尔按 JSON 文本（`4`、`1.5`、`true`）与 glob 匹配；`null`、数组、对象永不匹配。glob 使用 `literal_separator(true)`（与路径规则一致，`*` 不跨 `/`，`**` 可跨）。列出的每个参数都必须存在且命中，未列出的参数忽略；参数缺失或 `arguments` 不是 JSON 对象时规则不命中。
4. **优先级与回退不变**。工具名 `match` 与全部参数约束同时命中，规则才参与 Deny > Ask > Allow 合并；没有任何规则命中回落到基础决策（`Mcp` 默认 `Ask`：预览 `MCP <name>` / `args <shown>` + 六位确认，拒绝返回 `Declined` 且不发送 `tools/call`）。参数约束的 `deny` 仍返回 `Tool denied` 并计入连续拒绝计数；参数约束的 `allow` 与名称 `allow` 一样跳过六位确认但仍显示预览。
5. **审计不变**。预检/结果记录的 `target`、`rule_match`、`rule_matches` 仍只记完整工具名与名称 glob，不记参数值；`--rules-audit` 的字段集合与 `rule_source` 口径没有变化。
6. **全部来源可用**。`--rules FILE`、`--trust-rules DIR`、用户级 `~/.rcc/rules.json` 与 `--root` 自动发现的 `.rcc/rules.json`（deny-only）都接受 `arguments`；`Glob`/`Grep` 路径过滤、`allow-always` 记忆键（`Mcp:<name>:<args>`）、Hooks 的 `hook_input`、连续拒绝计数与其它工具的匹配目标均未改动。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` | 通过，无格式差异 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：160 单测 + 11 离线集成 = **171**（0.3.57 为 159 + 11 = 170；新增 1 个 permissions 单测 `mcp_rules_match_scalar_arguments_only_when_constrained`） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 258 tests in 37.672s`、Release `Ran 258 tests in 36.692s`，均 OK（12 个文件） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 11479/12271 = 93.53%（门限 85%；0.3.57 为 11324/12115 = 93.47%），coverage 轮 Python `Ran 258 tests in 43.665s` OK |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.58`；`target/release/rcc.exe` 10,785,792 字节（10.29 MiB；0.3.57 为 10,795,520 字节 / 10.30 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses（版本头随 0.3.58 重新生成） |
| 链接检查 | checked 1622 local links/anchors in 210 files; broken: 0（`python check_links.py .`） |
| 定向用例 | 新单测通过；`cargo test --locked permissions::` 25 项；`python tests/mcp_stdio.py McpStdio.test_agent_mcp_rules_match_scalar_arguments` 与 `python tests/rules.py Rules.test_invalid_and_duplicate_rules_fail_before_network` 定向各 1 项 OK |
| 修前失败样本 | `0.3.57` 基线 `b4c18d8` 分离工作树运行新 e2e：`Ran 1 test in 2.513s`、`FAILED (failures=1)`、`AssertionError: 2 != 0 : Invalid rules file`（`tests/mcp_stdio.py:369`，基线把 `arguments` 当未知字段、联网前退出码 2）；修后通过 |

## 四、为什么不是别的做法

- **在 `TargetRule` 上加 `arguments`，而不是新增独立的「参数规则」字段或文件**：规则命中必须同时看工具名与参数，二者拆开会让「哪条 deny 压过哪条 allow」的优先级无法定义；放在同一条规则里，Deny > Ask > Allow 合并、来源标签与审计口径全部原样复用。
- **只匹配标量文本，不做 JSON 结构匹配**：MCP 工具参数以字符串/数字/布尔为主；嵌套、数组长度等结构匹配会把规则文件变成一门查询语言，错误文案与审计都难以收敛；`null`/数组/对象永不匹配是可预测的失败闭合。
- **列出的参数全部命中（AND）、未列出的忽略**：规则只表达「关心的参数必须长这样」，不会被模型追加的新参数意外绕过，也不要求用户列全工具 schema 的每个字段。
- **保持审计不记参数**：参数可能含敏感正文，与 0.3.15 以来「审计不记参数」的口径一致；需要定位参数时看工具预览（`args <shown>`）。
- **不用 Hooks 做参数约束**：`PreToolUse` 可以 block，但没有启动期校验、没有规则来源/命中审计，也不能让 `allow` 跳过六位确认。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/permissions.rs` | 新增 `pub(crate) struct ArgumentRule { name, pattern }` 与 `matches(&serde_json::Value)`（字符串/数字/布尔转文本后 `rule_glob(pattern, true)` 匹配）；`TargetRule` 新增 `arguments: Vec<ArgumentRule>` 与 `applies(&Call)`（kind 一致、名称 glob 命中、参数约束全部命中），`explain_call` / `matched_rules` 改用 `applies`；抽出 `rule_glob(pattern, path_mode)`；`RawRule` 新增 `#[serde(default)] arguments: Option<BTreeMap<String, String>>`；`parse_source` 新增校验与文案；常量 `MAX_RULE_ARGUMENTS = 8`、`MAX_RULE_ARGUMENT_NAME_BYTES = 64` |
| `src/permissions.rs` 测试 | 新增单测 `mcp_rules_match_scalar_arguments_only_when_constrained`；`rules_file_validation_and_load_bounds` 追加 8 个非法 `arguments` 用例；隐式项目规则用例追加 deny + `arguments` 可加载 |
| `tests/mcp_stdio.py` | 新增 `test_agent_mcp_rules_match_scalar_arguments`：`deny mcp__demo__* {text: *secret*}` + `allow mcp__demo__echo {text: hello*}`，三次 `echo` 分别得到 `Tool denied` / `hello via arguments`（无确认）/ `Declined`（一次六位确认），服务器只收到 1 次 `call:echo` |
| `tests/rules.py` | `test_invalid_and_duplicate_rules_fail_before_network` 追加 4 个非法 `arguments` 规则（非 Mcp、非字符串值、坏 glob、空 glob）→ 退出码 2 且零请求 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.57` → `0.3.58` |
| `THIRD-PARTY.md` | 由 `python scripts/third_party.py` 重新生成版本头，`--check` 通过 |

## 六、验收条件

- `deny` + `arguments` 命中时返回 `Tool denied`、不发送 `tools/call`；`allow` + `arguments` 命中时跳过六位确认但仍打印 `MCP <name>` / `args` 预览；名称命中但参数不命中（含参数缺失、`null`/数组/对象、数字文本不同）时回落到基础决策（默认 `Ask` → 预览 + 六位确认，拒绝返回 `Declined`）。
- 多条规则同时命中时仍按 Deny > Ask > Allow 合并；参数约束的 `allow` 不能压过名称或参数的 `deny`；`explain_call` 的 `rule_match` 仍是名称 glob，`matched_rules` 只列出参数也命中的规则。
- 非法 `arguments`（非 Mcp 规则、非字符串值、超过 8 个、名称空/超 64 字节/含 NUL、glob 空/超 512 字节/含 NUL/不可编译）在联网前退出码 2 并打印对应文案；隐式 `.rcc/rules.json` 的 deny 规则可带 `arguments`，allow/ask 仍被拒。
- 全量门禁通过：Rust 160 + 11 + Python 258 = **429**；LLVM 行覆盖 93.53%（11479/12271）；Release `rcc 0.3.58`；第三方许可证清单与链接检查通过。

## 七、已知边界

- `arguments` 只对 `Mcp` 规则有意义；`Read`/`Edit`/`Write`/`Shell`/`Subagent` 等带 `arguments` 会在加载时报错，而不是被忽略。
- 只匹配标量：数字与布尔按 JSON 文本比较（glob `4` 同时匹配数字 `4` 与字符串 `"4"`，`1.5` 不匹配 `15`），`null`/数组/对象永不匹配；需要按嵌套结构约束时应改为整体 `ask`/`deny`。
- 参数 glob 使用 `literal_separator(true)`：`*` 不跨 `/`，需要跨分隔符时用 `**`；比较对象是 rcc 规范化后的 JSON 值，模型输出中的空白与键顺序不影响结果。
- 审计记录（`target`/`rule_match`/`rule_matches`）与 `--trace-tools` 仍不含参数值；参数约束命中与否只能从预览与结果状态推断。
- `Mcp` 参数大小上限（`MAX_ARGS_BYTES`）、工具名长度与其它规则的 1..64 条 / ≤16 KiB 限制不变；本批不新增开关。
- Linux/macOS 未在本机重新构建，结论限定为 Windows 11 x86_64 MSVC 本地实测；全部测试使用离线脚本与回环合成服务，未调用真实模型。
