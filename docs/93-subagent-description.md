# 93 · 子代理可选 description 标签（SUBAGENT-01）

日期：2027-01-02 · 版本：`0.3.52` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SUBAGENT-01](OPEN-ITEMS.md)。本批为 `Subagent` 增加可选 `description` 短标签：它只在需要审批时显示在确认预览里，不进入子代理上下文，也不改变权限匹配身份。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `0.3.51` 的 `Subagent` 参数只有 `prompt`，JSON schema 也只声明 `prompt` | 模型无法给子调用一个短标签；审批预览只能展示 prompt 摘要，同批或连续多个子调用难以区分 |
| 2 | `SubagentArgs` 使用 `deny_unknown_fields` | 模型若按惯性附带 `description`，整个调用解析失败、子代理不启动 |
| 3 | 权限匹配、审批标签、拒绝计数、Hook 输入与子代理入口都以 `prompt` 为身份 | 若把标签拼进 prompt 或替换 prompt，就会改变权限决策、审批范围和子请求内容 |

## 二、行为

1. `ToolInput::Subagent` 增加 `description: Option<String>`；`prompt` 规则不变：trim 后非空、UTF-8 ≤4096 字节、无 NUL。省略 `description` 的旧调用解析与 `wire_args` 输出不变。
2. 出现 `description` 字符串时：trim 后非空、Unicode 字符数 ≤120、不得含控制字符（`char::is_control`）；空白串、121 字符、换行/NUL、非字符串均判参数非法，按既有方式整批拒绝。合法标签保留原字符串（不 trim、不折叠换行）。
3. 工具 schema 在 `properties` 中声明可选 `description`（`type: "string"`、`maxLength: 120`、能力说明），`required` 仍只有 `["prompt"]`，`additionalProperties: false` 不变。
4. `wire_args` 将 `Subagent` 序列化为 `{"prompt": ...}`，仅在 `description` 为 `Some` 时追加 `description`；不写入其它字段。
5. 需要确认时，`prepare_subagent` 在 stderr 依次输出 `SUBAGENT`、`description <visible(description)>`（仅 `Some` 时）、`prompt <shown>`；`prompt` 仍把换行替换为空格、经 `edit::visible` 转义并按 512 字符截断附原字节数；`description` 经 `edit::visible` 转义后展示，其输入已拒绝控制字符。审批确认标签仍为完整原 `subagent:{prompt}`，确认逻辑不变。
6. 权限与子代理语义不变：`target_of`、`DenialTracker` 的 key、`hook_input` 的 `Subagent` 身份与规则匹配只看 `prompt`；`subagent::run` 只解构并发送 `prompt`。`description` 不进入子代理上下文、不改变审批 token、不改变内层权限。
7. 版本升至 `0.3.52`；不新增环境变量、配置项或依赖，不改变子代理 4 轮预算、只读快照、递归禁用或 `ask` 规则行为。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` | 全部通过；Rust 149 个单测 + 11 个离线集成（0.3.51 为 148 + 11，新增 1 个单测） |
| 专项单测 `cargo test --locked subagent` | 7 passed（`subagent::tests` 3、`tools::tests` 2、`permissions::tests` 2），142 filtered |
| 专项子代理 Python 套件 | `python tests/subagent.py` → `Ran 7 tests ... OK`（0.3.51 同为 7 项；本轮在既有用例中增加标签 schema、预览与 ask 断言） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 250 项，Debug 与 Release 两轮均 `Ran 250 tests ... OK`（58.305s / 58.553s） |
| `python scripts/coverage.py` | 门禁通过：`COVERAGE_EXIT=0`，`10713/11489 lines; required 85.0%`（93.25%；0.3.51 为 10601/11376 = 93.19%）；本轮 Python 77.376s |
| Release | `rcc --version` 输出 `rcc 0.3.52`；`target/release/rcc.exe` 10,799,616 字节（10.30 MiB；0.3.51 为 10,833,920 字节 / 10.33 MiB） |
| `python scripts/third_party.py --check` | 首次因版本头过期失败；运行 `python scripts/third_party.py` 重新生成后通过：头行 `rcc 0.3.52`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |
| `python C:/Users/ASUS/Desktop/code/check_links.py .` | `checked 1493 local links/anchors in 198 files; broken: 0` |
| 单测 `subagent_parse_and_batch_guard` | 接受带合法 `description` 的调用与 120 个中文字符；拒绝空白 `prompt`、4097 字节 `prompt`、`prompt` 含 NUL、缺 `prompt`、未知字段、空白/121 字符/换行/NUL/数字 `description`；不带 `--allow-subagent` 仍拒绝，`Read`+`Subagent` 混合批仍报 `Submit Subagent alone` |
| 单测 `subagent_description_schema_and_wire_roundtrip` | `wire_args` 对 `Some("Read the file")` 精确产出 `{"prompt":"inspect a.txt","description":"Read the file"}`，对 `None` 只产出 `{"prompt":"inspect"}`；重新 `parse` 原样回环；schema 的 `required` 为 `["prompt"]`、`description.type` 为 `string`、`maxLength` 为 120、`additionalProperties` 为 `false` |
| 单测 `subagent_ask_rules_match_prompts_without_changing_the_child` | `prompt` 命中 `ask` 规则时，带无关 `description` 仍为 `Ask`；无关 `prompt` 即使 `description` 等于规则模式仍为 `Allow`；只读子注册表仍为 `Deny` |
| e2e `test_subagent_ask_rule_requires_confirmation` | schema 断言 `description` 为 string、`maxLength` 120；Ask 预览含 `description Summarize the file`，并沿用六位确认与批准后才启动子代理的路径 |

## 四、为什么不是别的做法

- **可选字段而不是必填字段**：必填会破坏所有既有模型调用与历史样式；`#[serde(default)]` 让缺省为 `None`，`wire_args` 也不输出该键，保留 0.3.51 的调用形态。
- **独立字段而不是把标签拼进 prompt**：`prompt` 是权限规则、审批 token、拒绝计数、Hook 输入与子代理唯一用户消息的共同身份；复用 `prompt` 会让标签参与 `ask/allow/deny` 匹配、改变六位确认标签，并额外占用子代理上下文。
- **标签只进审批预览，不进子代理上下文**：它只是给人类看的一行短说明；不发送给子模型就不增加子请求 token，也不会让未经验证的标签被当成任务指令。
- **解析器校验 1..=120 字符、无控制字符，展示再经 `edit::visible`**：字符数上限与 schema `maxLength` 对齐；拒绝换行/NUL 等控制字符避免多行注入，`visible` 额外转义双向控制符。prompt 的既有有界预览不动，避免顺带改变 0.3.47 的审批行为。
- **不新增环境变量、配置或依赖**：只是一个可选参数与展示行，无需扩大配置面；版本与文档按惯例同步。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/lib.rs:41` | `ToolInput::Subagent { prompt: String, description: Option<String> }` |
| `src/tools.rs:22` | `wire_args`：`prompt` 总是输出，`description` 仅在 `Some` 时输出 |
| `src/tools.rs:102` | `SUBAGENT_DESCRIPTION_LIMIT = 120` 与 `SUBAGENT_DESCRIPTION` 说明 |
| `src/tools.rs:200` | `SubagentArgs` 严格解析（`deny_unknown_fields`、`#[serde(default)] description`）与 `valid_description` 校验；prompt 规则不变 |
| `src/tools.rs:397` | `schemas()` 的 `Subagent` 专属 schema：可选 `description`、`maxLength` 120、`required: ["prompt"]`、`additionalProperties: false` |
| `src/tools.rs:614` | `prepare_subagent`：`Some(description)` 时在 prompt 前打印 `description <visible>`；审批标签仍为 `subagent:{prompt}` |
| `src/permissions.rs:225` / `:724` | `target_of` 与 `DenialTracker::key` 对 `Subagent` 只取 `prompt` |
| `src/main.rs:143` | `hook_input` 对 `Subagent` 只取 `prompt` |
| `src/subagent.rs:38` | `subagent::run` 只解构 `prompt`，不向子请求发送 `description` |
| `src/tools.rs:958` / `:1025` | 解析与批量守卫、schema/wire 回环单测 |
| `src/permissions.rs:2060` | `subagent_ask_rules_match_prompts_without_changing_the_child` 增加带/不带标签的规则匹配断言 |
| `tests/subagent.py:51` / `:178` / `:190` | schema、Ask 预览与带 `description` 的 ask 调用断言 |
| `docs/27-subagent-v0.md` | 第 5 行后续变更追加 0.3.52 说明；v0 正文保持历史快照 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.51` → `0.3.52`；`THIRD-PARTY.md` 头行同步 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；Rust 单测 149、离线集成 11。
- 不带 `description` 的 `Subagent` 调用仍可解析、序列化与审批，输出与 0.3.51 一致。
- 带合法 `description` 的调用通过解析与 schema 校验，`wire_args` 保留标签，Ask 预览显示 `description <已转义标签>` 后接原有 prompt 预览。
- 空白、超长、控制字符或类型错误的 `description` 使调用解析失败；`description` 不影响 `Subagent` 规则匹配、审批 token、拒绝计数、Hook 身份与子代理上下文。
- `python scripts/verify.py` 退出 0：12 个文件 250 项，Debug 与 Release 两轮通过；`python scripts/coverage.py` 通过 85% 门禁，本批 10713/11489 = 93.25%。
- Release `rcc --version` 为 `rcc 0.3.52`；`THIRD-PARTY.md` 头行已同步且 `--check` 通过；文档链接检查 0 断链。

## 七、已知边界

- 仅在 Windows 11 x86_64 MSVC 本地实测；Unix 未在本机原生运行。
- `description` 是模型提供的展示标签，不是已核验的摘要；人类审批仍应看 `prompt`。标签只在需要确认的 `Ask` 路径显示；`Allow` 路径不打印，子代理上下文也看不到它。
- `description` 不参与权限规则、拒绝计数、Hook 输入、审批 token 与子代理 prompt；本批没有新增独立的标签存储或审计字段。
- JSON Schema 只声明 `maxLength: 120`；空白串、无控制字符和无 NUL 由解析器校验（工具说明写明限制），不依赖客户端执行 schema。
- 长度按 Unicode 标量值（`char`）计数，不按字节或字素簇；120 个组合 emoji 可能按多个字符计数。合法标签保留首尾空白，仅用 trim 判断是否非空。
- 显式 `description: null` 经 serde 的 `Option` 反序列化视同省略（`None`），虽然 schema 只声明 `string`；严格客户端应省略该键。
- 其余 SUBAGENT-01 边界不变：仍为同步、单调用、无后台/并发/worktree、无模型或工具子集选择、无结构化返回、非 OS/进程隔离。
