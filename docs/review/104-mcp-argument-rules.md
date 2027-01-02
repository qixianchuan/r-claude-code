# 104 · Mcp 规则按参数约束复核

日期：2027-01-02 · 版本：`0.3.58` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md) · 设计稿：[99 · Mcp 规则按参数约束](../99-mcp-argument-rules.md)

## 一、范围

- 目标：让 `Mcp` 规则可以用可选 `arguments` 对象（参数名 → glob）约束参数；只有工具名与全部参数约束同时命中的调用才算规则命中；优先级、回退、审批预览、连续拒绝计数与审计口径不变。
- 基线：`master` `b4c18d8`（`0.3.57`）；开发分支 `feat/0.3.58`。
- 生产改动：仅 `src/permissions.rs`（`ArgumentRule`、`TargetRule::applies`、`explain_call` / `matched_rules` 过滤、`rule_glob`、`RawRule.arguments`、`parse_source` 校验、两个常量）。
- 测试改动：`src/permissions.rs` 新增 1 个单测 `mcp_rules_match_scalar_arguments_only_when_constrained`，`rules_file_validation_and_load_bounds` 追加 8 个非法用例，隐式项目规则用例追加带 `arguments` 的 deny；`tests/mcp_stdio.py` 新增 1 个端到端用例 `test_agent_mcp_rules_match_scalar_arguments`；`tests/rules.py` 的 `test_invalid_and_duplicate_rules_fail_before_network` 追加 4 个非法规则。
- 文档改动：新增 `docs/99-mcp-argument-rules.md` 与本复核；同步 `docs/29`、`docs/30`、`docs/31`、`docs/33`、`docs/35` 的边界描述、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md` 与重新生成的 `THIRD-PARTY.md`。
- 本批规模：Rust 单测 159 → **160**（+1）+ 离线集成 11，Python 257 → **258**（+1，12 个文件），合计 427 → **Rust 160 + 11 + Python 258 = **429****。

## 二、修前失败样本

在 `0.3.58` 代码合入前，用 `0.3.57` 基线 `b4c18d8` 创建干净的分离工作树与独立 `CARGO_TARGET_DIR` 构建 debug `rcc`，在主工作树以该二进制运行新增 e2e `McpStdio.test_agent_mcp_rules_match_scalar_arguments`：

- 修前 0.3.57 基线 `b4c18d8`（分离工作树、独立 `CARGO_TARGET_DIR` 构建 debug 二进制）运行新 e2e `tests/mcp_stdio.py::test_agent_mcp_rules_match_scalar_arguments`：`Ran 1 test in 2.513s`、`FAILED (failures=1)`、`AssertionError: 2 != 0 : Invalid rules file`（`tests/mcp_stdio.py:369`）。基线的 `RawRule` 带 `deny_unknown_fields`，把 `arguments` 当未知字段整体拒绝，rcc 联网前退出码 2、没有发出任何 mock 请求；修后同一用例通过，服务端只收到一次 `call:echo`。

## 三、风险与决策

1. **规则命中口径分裂**：若参数约束与工具名分开匹配，Deny > Ask > Allow 的合并对象就不明确。本批把 `arguments` 放在同一条 `TargetRule` 上，`applies` 要求 kind、名称 glob 与全部参数约束同时命中，`explain_call` / `matched_rules` 只看 `applies`；单测断言 `hello secret` 被名称 `deny` 压过参数 `allow`，`matched_rules` 只列出参数也命中的规则。
2. **放宽审批的误配**：`allow` 规则带 `arguments` 时只对列出的参数负责，未列出的参数被忽略；glob 采用 `literal_separator(true)`，`*` 不跨 `/`，与路径规则一致，降低 `*` 误放行长文本的概率。文档明确「只放行关心的参数、未列出参数忽略」。
3. **非标量值的歧义**：数组/对象/`null` 不参与匹配（永不命中），数字与布尔按 JSON 文本比较，因此 glob `4` 同时匹配 `4` 与 `"4"`；单测钉死 `{"o":null}` / `{"o":[1]}` / `{"o":{"x":1}}` / `{}` 回落到 `Ask`，`{"count":4,"flag":true}` 与字符串形式都命中。
4. **规则文件注入面扩大**：`arguments` 只接受字符串值（非字符串由 serde 报 `Invalid rules file`），1..8 个约束、名称 ≤64 字节、glob ≤512 字节、无 NUL、可编译，所有错误与既有规则错误同样在联网前退出码 2；非 `Mcp` 规则带 `arguments` 直接报错而不是忽略，避免用户以为约束生效。
5. **审计泄露参数**：保持 `target` / `rule_match` / `rule_matches` 只记工具名与名称 glob，不记参数值，与「审计不记参数」口径一致；单测断言 `target_of` 仍是 `mcp__demo__echo`。
6. **隐式项目规则被放宽**：`.rcc/rules.json` 仍只接受 deny，带 `arguments` 的 deny 可加载（Project 来源），allow/ask 仍被拒；单测覆盖。
7. **对其它工具的回归**：`Glob`/`Grep` 的路径过滤、`Read` 的 Deny 传播、`allow-always` 记忆键、Hooks 的 `hook_input`、连续拒绝计数均未改；既有 permissions 24 个单测与全部 e2e 无需修改即通过。

## 四、实现期修正

- **apply_patch 锚点不匹配**：首批对常量区的 `apply_patch` 因上下文行与格式化后的文件不一致被整体拒绝（未写入任何文件），改用 node:fs 精确字符串替换完成生产代码编辑。
- **编译修正**：首版 `ArgumentRule::matches` 直接写 `Glob` 不在作用域（`globset::Glob`），match 分支返回 `&str` 与 `String` 混用，改为 `text.clone()` 与 `_ => return false` 后通过。
- **测试插入锚点**：首次插入单测时 `cargo fmt` 已重排过文件中的非法用例表，基于旧文本的锚点匹配失败且程序在写入前中止（无半成品）；重新读取表尾后以 `nul-pattern` 条目为锚插入。
- **宏拼写**：新单测中 4 处 `assert_eq(` 漏掉 `!`，编译报 `cannot find function assert_eq`，补齐后 25 个 permissions 单测通过。
- **版本升级后的 `--locked` 失败**：`Cargo.toml` 改为 `0.3.58` 后执行一次不带 `--locked` 的 `cargo build` 更新 `Cargo.lock` 中 `rcc` 的版本行，随后 `--locked` 门禁通过；`THIRD-PARTY.md` 重新生成使版本头为 `rcc 0.3.58`。
- **生成文件与清理**：红灯用分离工作树与独立目标目录已删除，无残留；主工作树未混入基线构建产物。

## 五、结果

| 检查 | 结果 |
|---|---|
| `cargo fmt --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：160 单测 + 11 离线集成 = **171**（0.3.57 为 159 + 11 = 170；新增 1 个 permissions 单测 `mcp_rules_match_scalar_arguments_only_when_constrained`） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 258 tests in 37.672s`、Release `Ran 258 tests in 36.692s`，均 OK（12 个文件） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 11479/12271 = 93.53%（门限 85%；0.3.57 为 11324/12115 = 93.47%），coverage 轮 Python `Ran 258 tests in 43.665s` OK |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.58`；`target/release/rcc.exe` 10,785,792 字节（10.29 MiB；0.3.57 为 10,795,520 字节 / 10.30 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses |
| 链接检查 | checked 1622 local links/anchors in 210 files; broken: 0（`python check_links.py .`） |
| 修前失败样本 | `0.3.57` 基线 `b4c18d8` 分离工作树运行新 e2e：`Ran 1 test in 2.513s`、`FAILED (failures=1)`、`AssertionError: 2 != 0 : Invalid rules file`（`tests/mcp_stdio.py:369`，基线把 `arguments` 当未知字段、联网前退出码 2）；修后通过 |
| 定向用例 | 新单测通过；`cargo test --locked permissions::` 25 项；`python tests/mcp_stdio.py McpStdio.test_agent_mcp_rules_match_scalar_arguments` 与 `python tests/rules.py Rules.test_invalid_and_duplicate_rules_fail_before_network` 定向各 1 项 OK |
| 本批测试账 | Rust 160 + 11 + Python 258 = **429**（0.3.57 为 427） |

## 六、未实测与边界

- `arguments` 只对 `Mcp` 规则有意义，其它工具带 `arguments` 在加载时报错；只匹配标量文本，数字/布尔按 JSON 文本比较，`null`/数组/对象永不命中；参数 glob 为 `literal_separator(true)`。
- 审计与 `--trace-tools` 仍不记参数值；参数约束命中与否只能从预览与结果状态推断；本批不新增开关，也不改变 `MAX_ARGS_BYTES` 与规则条数/大小上限。
- 未用真实模型验证；全部端到端使用回环合成模型服务与脚本化 stdio MCP 服务，符合本仓库离线验收口径。Linux/macOS 未在本地复跑，仅依赖跨平台 Rust 代码与 CI 配置；本批结论限定为 Windows 11 x86_64 MSVC 本地实测。
