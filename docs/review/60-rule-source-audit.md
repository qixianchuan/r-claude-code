# 60 · 规则命中来源审计（PERM-03 第三批）

日期：2026-12-31 · 版本：`0.3.17` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **PERM-03** 剩余项“规则命中来源审计”。现有预检审计记录 `base/decision`，但无法看出决策来自 CLI 授权下限、CLI `--rules`、项目 `--trust-rules` 还是用户 `~/.rcc/rules.json`，也不知道命中了哪条 `match` 模式。本批给 `TargetRule` 加来源标签，预检审计增加 `rule_source` 与 `rule_match` 字段。

## 改前评审

### 范围

- `src/permissions.rs`：
  - 新增 `RuleSource { Cli, Project, User }`（`as_str()` → `"cli"`/`"project"`/`"user"`），`TargetRule` 增加 `source` 字段；`Rules::load` / `parse` 默认 `Cli`，`load_project` 标记 `Project`，`load_user_from` 标记 `User`。
  - `Policy` 新增 `explain_call(&self, call) -> (Decision, Option<(RuleSource, &str)>)`：在既有 `decide_call` 规则基础上同时返回命中的最高优先级 rule（Deny > Ask > Allow；同优先级保留合并顺序中先出现者：用户→CLI→项目）；`decide_call` 委托它返回 decision，行为不变。
  - `append_audit` 增加参数 `source: &str, pattern: Option<&str>`，JSON 增加 `rule_source`、`rule_match`；`repeated_denial` 覆盖时 `rule_source="repeated_denial"`、`rule_match=null`；无规则命中时 `rule_source="base"`、`rule_match=null`。
- `src/tools.rs`：`precheck` 用 `explain_call` 获取 matched 并传给 `append_audit`；决策/拒绝/审计失败闭合行为不变。
- `tests/rules.py`：审计回环断言 `rule_source="cli"` / `rule_match="secret.txt"` 与 base 的 `rule_source="base"` / `rule_match=null`。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.16` → `0.3.17`。
- 文档：新增设计/复核并同步 README、35/56、OPEN-ITEMS 等。

### 决策

1. **只标最高优先级命中**：一条预检记录只写最终决定来源与模式；多条同优先级规则命中时保留先出现者（合并顺序 user → cli → project），不枚举全部匹配。
2. **base 与规则来源区分**：未命中 target rule 时写 `rule_source="base"`（决策来自 CLI 授权下限 `Policy::decide`）；Glob/Grep 的路径过滤规则不参与调用级决策，仍记 `base`。
3. **重复拒绝覆盖**：`repeated_denial=true` 时决策由拒绝计数封锁改写为 `deny`，来源写 `repeated_denial`，不冒充某条规则。
4. **不记录文件路径/用户 home**：来源只写类别字符串，不写具体规则文件路径；`rule_match` 写命中的 glob pattern（已在规则文件校验 ≤512 字节，审计仍可读）。
5. **结果审计不变**：`phase=result` 仍只写 `status`，不重复写规则来源；只增强预检记录。

### 风险

1. **优先级/顺序语义**：同优先级多条命中时选先出现者，可能不是用户“最后写的那条”；文档明确合并顺序，不承诺后写覆盖。
2. **规则模式敏感**：`rule_match` 可能包含路径 glob 字符串；规则文件本身已明文，审计记录长度仍受规则 512 字节上限约束，不另截断但来自已校验规则。
3. **兼容性**：预检 JSON 新增字段，旧消费者忽略；测试断言旧字段保持不变。
4. **Glob/Grep 过滤路径不反映逐文件规则**：调用级审计仍只写 base；逐文件过滤没有独立审计（PERM-03 既有边界）。

### 验收口径

- 既有审计回环（CLI deny secret / allow ok）产出 `rule_source="cli", rule_match="secret.txt"` 与 `rule_source="base", rule_match=null`；Rust 预检闭合测试保持通过并补充字段断言。
- 既有用户/项目规则加载测试补来源断言（User/Project）；Policy 优先级行为不变。
- 全量 `verify.py`、`coverage.py`、版本 `0.3.17`、Release 体积按实际回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `b79e6b06`（`0.3.16`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| `TargetRule` 来源字段 | 新增 `RuleSource { Cli, Project, User }` 与 `source` 字段；`load` / `load_project` / `load_user_from` 分别经 `parse_source` 打标；测试辅助 `Rules::parse` 保留为 CLI 默认 |
| 决策行为不变 | `Policy::decide_call` 委托 `explain_call`，`Deny > Ask > Allow` 合并逻辑、CLI 硬下限、Glob/Grep 早退均原样保留；`explain_call` 只在同优先级时保留先出现者，与旧折叠结果等价 |
| 预检审计字段 | `rule_source`: 规则命中 → `user`/`cli`/`project`，无命中 → `base`，`repeated_denial` 覆盖 → `repeated_denial`；`rule_match`: 命中 pattern 或 `null`；既有 `time_ms/phase/tool/target/base/decision/repeated_denial` 字段与顺序不变 |
| 结果审计 | `append_result_audit` 未改，`phase:"result"` 仍只写 `status` |
| 失败闭合 | `append_audit` 写失败仍返回 `Tool denied: permission audit failed (…)`；调用处仅多传 `source/pattern`，未改变拒绝语义 |
| 代码格式与卫生 | `cargo fmt --check` 通过（首次 `verify.py` 因 `tools.rs` 换行未过，执行 `cargo fmt` 后重跑通过）；无新依赖、无新文件权限面 |
| 测试覆盖 | Rust 119（108 单测 + 11 离线集成）+ Python 215 = **334** 全部通过（Debug 与 Release 两轮 Python）；新增/扩展断言覆盖 CLI 命中、base 未命中、User/Project 来源打标；`repeated_denial` 来源由既有重复拒绝测试路径间接覆盖 |
| 覆盖率 | LLVM 行覆盖 **8288/8954 = 92.56%**（permissions.rs 1312 行/37 未覆盖 = 97.18%）；较 `0.3.16` 总行数 8915→8954、覆盖 8254→8288，未覆盖 661→666，门槛 85% 通过 |
| Release | `rcc 0.3.17`，`rcc.exe` **10,757,632 字节（10.26 MB）**，较 `0.3.16` +15,904 字节 |
| 文档同步 | 新增 `docs/58-rule-source-audit.md`；同步 `docs/35-rules-audit.md`、`docs/56-permission-result-audit.md`、`docs/19-source-guide.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：`rule_match` 直接透出规则 pattern（未额外截断，受规则 512 字节校验约束）；Glob/Grep 逐文件规则仍无逐文件审计，保留在 PERM-03 边界。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 215 tests ... OK`（Debug 与 Release 两轮）；`cargo fmt --check` 通过。
- `coverage.py`：`Coverage gate passed: 8288/8954 lines; required 85.0%`；`TOTAL ... 8954 666 92.56%`。
- `rcc.exe --version`：`rcc 0.3.17`；`Length 10757632`。

