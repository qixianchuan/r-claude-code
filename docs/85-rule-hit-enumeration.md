# 85 · 权限规则全量命中枚举

日期：2027-01-02 · 版本：`0.3.44` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](OPEN-ITEMS.md)（“全量命中规则枚举”）。本批为预检审计记录新增附加字段 `rule_matches`，让一次调用命中的全部规则可见，同时保持既有 `rule_source` / `rule_match` 与结果记录不变。

> 后续变更：`0.3.54` 起结果记录对 `status:"denied"` 增加封闭 `reason`（[95](95-result-denial-reason.md)），`rule_matches` 与 `rule_source`/`rule_match` 仍只属于预检记录。下文保留 `0.3.44` 历史快照。

## 一、问题

| # | 现象 | 后果 |
|---|------|------|
| 1 | 预检审计只记录最高优先级的一条胜出规则（`rule_source` / `rule_match`） | 同时命中的其它规则在审计中不可见，无法还原多条规则叠加时的全貌 |
| 2 | 规则按 user → cli → project 顺序加载并合并，allow/ask/deny 取最严格 | 出现“为什么是这条规则生效”“别的来源还有哪些命中”时只能重读规则文件和实现 |
| 3 | 既有字段已被 `rule_source` / `rule_match` 消费方依赖 | 直接把 `rule_match` 改成数组会破坏已有 JSONL 消费方 |

## 二、行为

1. 既有 `rule_source` / `rule_match` 语义保持不变：命中规则时为最高优先级胜出规则的来源与 match；`base`（无规则命中、使用能力下限）或 `repeated_denial`（连续拒绝封锁）时为 `null`。
2. 每条 `phase=precheck` 记录新增附加字段 `rule_matches`，始终存在：无任何规则命中时为 `[]`，否则按 `target_rules` 的加载顺序（user → cli → project）列出所有命中的目标规则。
3. 每个元素为 `{"source": ..., "decision": ..., "match": ...}`：`source` 为 `user` / `cli` / `project`（`RuleSource::as_str`）；`decision` 为 `allow` / `ask` / `deny`（`decision_name`）；`match` 为该条规则的 pattern。
4. `rule_matches` 只按“规则类型等于调用类型且 pattern 匹配调用目标”过滤，不受能力下限、`Deny > Ask > Allow` 合并结果以及 `repeated_denial` 标记影响：即使调用最终被 base Deny 或连续拒绝封锁，仍列出语法上命中的全部规则。
5. `Glob` / `Grep` 的调用级 `rule_matches` 恒为 `[]`：`Read` 的 deny 规则在搜索时按候选路径逐条过滤，不落在这条调用级记录里。
6. `phase=result` 记录（`append_result_audit`）不新增字段；决策、审批流程、审计写入的加锁/轮转/写失败闭合与调用取消语义均不变。
7. 审计仍是显式开启（`--rules-audit FILE`）才写入；不开启时不产生额外记录。

## 三、实测事实

| 场景 | 结果 |
|------|------|
| `cargo test --locked` | 139 个单测 + 11 个离线集成全部通过（0.3.43 为 138 + 11） |
| `python scripts/verify.py` | Python 12 个文件 240 项（`edit` 33 / `hooks` 12 / `mcp` 9 / `mcp_stdio` 12 / `network` 43 / `providers` 16 / `rules` 17 / `search` 6 / `session` 49 / `shell` 18 / `skills` 19 / `subagent` 6）；Debug 与 Release 两轮均 `Ran 240 tests ... OK` |
| `python scripts/coverage.py` | 门禁通过：`10055/10811 lines; required 85.0%`（93.01%；0.3.43 为 9958/10711 = 92.97%） |
| Release | `rcc --version` 输出 `rcc 0.3.44`；`target/release/rcc.exe` 10,783,744 字节（10.28 MiB） |
| e2e `tests/rules.py::test_rules_audit_enumerates_all_matching_rules` | 用户级 allow `echo *`、CLI allow `echo multi`、项目级 allow `echo *`：Shell 调用的 precheck `base=ask` / `decision=allow` / `rule_source=user` / `rule_match=echo *`，`rule_matches` 依次三条（source 为 user/cli/project）；result 记录不含 `rule_matches`。第二段：Read 命中 base（`rule_source=base`、`rule_match=null`、`rule_matches=[]`），Glob 调用级 `decision=allow`、`rule_source=base`、`rule_matches=[]` |
| Rust 单测 `matched_rules_lists_every_hit_while_explain_call_keeps_the_winner` | 规则命中三条时 `explain_call` 仍只给 Deny 胜出者，`matched_rules` 返回按加载顺序的全部三条；base 规则为 Deny 时 `explain_call=(Deny, None)` 而 `matched_rules.len()==3`；Glob 的 `matched_rules` 为空 |
| 首败记录 | e2e 初版把 `--allow-shell` 与 `--share-project` 放在同一调用，退出码 2 且 stderr 为 `--allow-shell cannot be combined with file access flags`，未到达审批与审计断言；拆成 Shell 段与文件访问段后通过 |

## 四、为什么不是别的做法

- **不改 `rule_match` / `rule_source` 的结构**：它们是现行审计 schema 的既成字段，改为数组或对象会让已有日志消费方和单测破坏；新字段以附加方式演进，旧读取方可以忽略。
- **不新增第二种规则优先级合并算法**：`matched_rules` 只做语法层过滤（`rule.kind == call.kind()` 且 `rule.matches(target)`），不复用胜出合并；这样与“全量命中”的语义一致，也避免把 base 下限或拒绝计数伪装成规则命中。
- **不在 result 记录重复枚举**：结果记录的职责是执行结果与审批方式，重复一份命中列表只会增加日志体积并引入两份数据不一致的风险。
- **不为 Glob/Grep 逐路径枚举**：这两类工具的规则过滤发生在候选搜索内部（每个路径分别判断），不属于“一次调用命中某条规则”的调用级审计模型；硬塞进调用记录会误报为调用本身被规则决定。
- **参数保持 7 个而非打包成新结构**：直接给 `append_audit` 加 `hits: &[RuleHit<'_>]` 是最小改动；`RuleHit` 借用 pattern 避免复制规则文本。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|------|------|
| `src/permissions.rs:65` | `pub(crate) struct RuleHit<'a>`：`decision` / `source` / `pattern` 三字段，`Clone, Copy, Debug, PartialEq, Eq` |
| `src/permissions.rs:173` | `Policy::matched_rules(&self, call: &Call) -> Vec<RuleHit<'_>>`：`Glob`/`Grep` 返回空，其余按 `target_rules` 顺序过滤并映射 `RuleHit` |
| `src/permissions.rs:599` | `append_audit(path, call, base, decision, repeated, matched, hits)`：预检记录构造 `rule_matches` 数组并在 `rule_match` 后写入 `"rule_matches"`（`:640`） |
| `src/tools.rs:291` | `ToolRegistry::precheck`：审计分支调用 `self.policy.matched_rules(call)`（`:297`）并把 `&hits` 传给 `append_audit` |
| `tests/rules.py:286` | e2e `test_rules_audit_enumerates_all_matching_rules`：两段调用锁定三来源全量枚举、base 空数组、Glob 空数组、result 不含新字段 |
| `src/permissions.rs:1782` | 单测 `matched_rules_lists_every_hit_while_explain_call_keeps_the_winner`：胜出者不变与全量列表、base Deny 与 Glob 边界 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；单测 139、离线集成 11。
- `python scripts/verify.py` 退出 0：Python 全部 12 个文件 240 项，Debug 与 Release 两轮均通过。
- `python scripts/coverage.py` 通过门禁（85%），本批结果为 10055/10811 = 93.01%。
- 预检 JSONL 每条都含 `rule_matches` 数组；无规则命中为 `[]`；命中按 user → cli → project 加载顺序；result 记录不含该字段。
- `rule_source` / `rule_match` / `decision` / `base` / `repeated_denial` 等既有字段语义与值不变。

## 七、已知边界

- 只记录调用级命中：`Glob`/`Grep` 逐路径过滤不逐文件进入审计（`rule_matches` 为空数组）。
- 不记录规则文件的绝对路径、规则拒绝原因的完整解释、审批耗时或输出内容；仍不是完整安全事件日志。
- `allow-always` 交互记忆、拒绝原因审计、多代/压缩轮转、跨会话信任持久化仍不在本批范围（见 OPEN-ITEMS · PERM-03）。
- 规则文件仍在每次调用时重新读取；本批不改变缓存/加载策略。
- 实测仅在 Windows 11 x86_64 MSVC 完成；Linux/macOS 依赖同一份 Rust 单元与跨平台 Python 套件（本机未原生运行）。
