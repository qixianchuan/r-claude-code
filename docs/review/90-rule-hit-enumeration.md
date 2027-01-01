# 90 · 权限规则全量命中枚举复核

日期：2027-01-02 · 版本：`0.3.44` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)；设计稿：[85 · 权限规则全量命中枚举](../85-rule-hit-enumeration.md)。

## 一、范围

- 实现：`src/permissions.rs` 新增 `RuleHit` 与 `Policy::matched_rules`，`append_audit` 增加 `hits` 参数并在预检 JSON 写入 `rule_matches`；`src/tools.rs` 的 `precheck` 计算并传入命中列表。
- 范围边界：仅预检记录新增字段；`rule_source` / `rule_match`、决策与审批、结果记录、审计加锁/轮转/写失败闭合逻辑不改。
- 测试：`src/permissions.rs` 新增 1 个单测并扩展现有审计单测；`tests/rules.py` 新增 e2e `test_rules_audit_enumerates_all_matching_rules`。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.44`；分支 `feat/0.3.44`，基线 `6e30e08`（`0.3.43`）。

## 二、修前失败样本

- 0.3.43 的预检记录只有 `rule_source` / `rule_match`：e2e 场景（用户级 allow `echo *`、CLI allow `echo multi`、项目级 allow `echo *`）中，Shell 调用只能看到胜出者 `rule_source=user`、`rule_match=echo *`，CLI 与项目级的另外两条命中完全不可见；新断言 `shell['rule_matches']` 在旧实现下会直接 `KeyError`。
- 对 base Deny 的调用（无规则命中，`rule_source=base`、`rule_match=null`）旧记录无法表达“调用最终被 base 拒绝但语法上仍有规则命中”；新单测 `matched_rules_lists_every_hit_while_explain_call_keeps_the_winner` 在旧接口下无 `matched_rules` 可调用。
- 实现期首次运行 e2e 的失败不是本批功能缺陷：测试初版把 `--allow-shell` 与 `--share-project` 放一起，进程以退出码 2 拒绝（stderr：`--allow-shell cannot be combined with file access flags`），尚未进入审批与审计断言。

## 三、风险与决策

1. 向后兼容：以新增字段方式扩展预检 JSON，不改既有字段类型与取值；`rule_matches` 始终存在（无命中为 `[]`），消费方可直接读取而无需判空。
2. 枚举口径：只做规则语法过滤（类型一致 + pattern 匹配），不叠加 base 下限、胜出合并或 `repeated_denial`；`RuleHit.decision` 是规则自身的判定，不是调用最终决策。
3. 顺序：沿用 `target_rules` 加载顺序（user → cli → project；显式 `--trust-rules` 的项目规则在 cli 之后追加），不按严重度重排，保证审计顺序与合并前规则列表一致。
4. `Glob`/`Grep` 调用级不枚举：这两类工具的规则在搜索内部按候选路径逐条过滤（deny 剔除候选），返回空数组避免把逐路径结果误记成调用命中。
5. result 记录不新增字段：避免重复数据与日志膨胀；审批方式与状态仍由既有 `append_result_audit` 记录。
6. 接口：`append_audit` 由 6 参增至 7 参（clippy 默认 `too_many_arguments` 阈值为 7，不会触发）；`RuleHit` 借用 `pattern` 无字符串复制开销；`matched_rules` 只读 `target_rules`，复杂度与规则数线性。
7. 未改动写入路径：预检仍先写审计再决策/执行，写入失败保持 fail-closed；加锁与轮转由既有测试继续覆盖。

## 四、实现期修正

- 升级版本后需先执行 `cargo check --offline --all-targets` 刷新 `Cargo.lock` 的 `rcc` 版本，随后 `--locked` 门禁才可通过（直接 `--locked` 会因 lock 过期失败）。
- e2e `test_rules_audit_enumerates_all_matching_rules` 首跑因 `--allow-shell` 与 `--share-project` 互斥而退出 2：拆成两段独立调用——Shell 段（`--allow-shell --rules ... --trust-rules ROOT --rules-audit audit`）与文件访问段（`--share-project ... --rules-audit base-audit`），分别断言 precheck/result 记录。
- 文件访问段覆盖了 Read（base、`rule_match=null`、`rule_matches=[]`）与 Glob（`decision=allow`、`rule_source=base`、`rule_matches=[]`），并循环断言两条 result 记录均不含 `rule_matches`。

## 五、结果

- Rust：139 个单测 + 11 个离线集成 = 150（0.3.43 为 138 + 11 = 149），`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 240 项（0.3.43 为 239，+1 条 e2e）；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 240 tests ... OK`（29.716s / 27.824s）。
- 覆盖率：`scripts/coverage.py` 通过，`10055/10811 lines; required 85.0%` = 93.01%（0.3.43 为 9958/10711 = 92.97%）。
- Release：`rcc --version` → `rcc 0.3.44`；`target/release/rcc.exe` 10,783,744 字节（10.28 MiB；0.3.43 为 10,717,696 字节 / 10.22 MiB）。
- 合计测试 390 项。

## 六、未实测与边界

- 审计只覆盖调用级命中；`Glob`/`Grep` 的逐路径规则过滤没有逐文件审计记录（`rule_matches` 为空数组是设计边界，不是遗漏）。
- 旧审计消费方若采用拒绝未知字段的严格 schema 校验，需要允许 `rule_matches`；本批仅保证 JSONL 可被现有解析方式读取，未对第三方消费端做实测。
- `allow-always` 交互记忆、拒绝原因审计、多代/压缩轮转、跨会话信任持久化、Shell 语法解析、MCP 参数匹配仍不在范围内（见 OPEN-ITEMS · PERM-03）。
- 规则文件仍在每次调用时重新读取；命中枚举不引入缓存，未测试超大规则集（> 16 KiB 规则文件被加载上限拒绝）下的性能。
- 实测仅在 Windows 11 x86_64 MSVC 进行；Linux/macOS 未原生运行本批测试（依赖 CI 的跨平台 verify）。
