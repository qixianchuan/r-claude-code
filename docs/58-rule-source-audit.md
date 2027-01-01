# 58 · 规则命中来源审计（PERM-03 第三批）

日期：2026-12-31 · 版本：`0.3.17` · 平台：Windows x86_64 MSVC

`--rules-audit` 的预检记录原先只有 `base`/`decision`/`repeated_denial`，能看出最终决定但看不出它来自 CLI 下限、CLI `--rules`、项目 `--trust-rules` 还是用户 `~/.rcc/rules.json`，也不知道命中了哪条模式。本批给 `TargetRule` 加来源标签，并在预检审计中增加 `rule_source` 与 `rule_match`。

> 后续变更（`0.3.44`）：`rule_source`/`rule_match` 语义不变（仍只记最高优先级胜出规则）；预检记录新增 `rule_matches` 按加载顺序枚举全部匹配的 target rule。详见 [85 · 权限规则全量命中枚举](85-rule-hit-enumeration.md)。

## 改动

### 来源标签

`src/permissions.rs`：

```rust
pub enum RuleSource { Cli, Project, User }
impl RuleSource { pub fn as_str(self) -> &'static str { ... } } // "cli" / "project" / "user"

pub(crate) struct TargetRule {
    kind: Kind, pattern: String, decision: Decision, path_mode: bool,
    source: RuleSource,
}
```

- `Rules::parse_source(text, source)` 统一构造；`load` 标 `Cli`，`load_project` 标 `Project`，`load_user_from` 标 `User`；测试辅助 `Rules::parse(text)` 等价 CLI。
- 合并不变：`registry()` 仍按 user → CLI → project 顺序把规则追加进 `Policy.target_rules`。

### 命中说明

`Policy::explain_call(&self, call) -> (Decision, Option<(RuleSource, &str)>)` 与既有 `decide_call` 共用遍历：

1. CLI 硬下限 `base = Deny` → `(Deny, None)`。
2. `Glob`/`Grep` 路径过滤不按 pattern 参数裁决 → `(base, None)`。
3. 其余工具遍历匹配规则，保持 `Deny > Ask > Allow` 合并；同优先级保留合并顺序中先出现者（user → CLI → project），记录其来源与 `pattern`。
4. 无规则命中 → `(base, None)`。

`decide_call(call)` 直接返回 `explain_call(call).0`，决策行为与原实现一致。

### 审计字段

`append_audit` 预检 JSON 新增：

| 字段 | 取值 | 含义 |
|---|---|---|
| `rule_source` | `user` / `cli` / `project` | 最终决定来自某条 target rule 时的规则来源 |
| | `base` | 未命中 target rule，决定来自 CLI 授权下限 |
| | `repeated_denial` | 重复拒绝计数把决定封锁为 deny，不冒充规则 |
| `rule_match` | 字符串或 `null` | 命中规则的 `match` glob（已在校验时限制 ≤512 字节）；base / repeated_denial 为 `null` |

`phase:"result"` 记录不变，仍只写 `status`，不重复写规则来源。

## 边界

- `rule_source`/`rule_match` 只记录最高优先级命中的一条规则；同优先级多条命中时记录先出现者，也不承诺“后写覆盖”。（`0.3.44` 起预检记录另以 `rule_matches` 按加载顺序列出全部匹配；见 [85](85-rule-hit-enumeration.md)。）
- `Glob`/`Grep` 逐文件路径过滤没有逐文件审计，调用级记录仍为 `rule_source:"base"`（PERM-03 既有边界）。
- 审计不写规则文件绝对路径或用户 home，只写来源类别；`rule_match` 直接取自已校验规则文件，不额外截断。
- 旧审计消费者可忽略新增字段；既有字段与顺序不变。

## 测试

- Rust：`permissions.rs` 预检审计单测补 `rule_source="cli"`, `rule_match="secret.txt"` 与 `rule_source="base"`, `rule_match=null` 断言；`user_rules_load_from_state_home`、`project_rules_load_only_from_safe_trusted_layout` 补 `RuleSource::User/Project` 断言。
- Python：`tests/rules.py` 审计回环断言 CLI 命中与 base 两条预检记录的新字段，`phase` 顺序与结果记录不变。
- 全量：`python scripts/verify.py`（Debug/Release）通过，Rust 119（108 单测 + 11 离线集成）+ Python 215 = **334**；`python scripts/coverage.py`：LLVM 行覆盖 **8288/8954 = 92.56%**（permissions.rs 97.18%，1312 行 37 未覆盖）；Release `rcc.exe` **10,757,632 字节（10.26 MB）**。
