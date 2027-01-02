# 95 · 拒绝结果的原因入审计（PERM-03）

日期：2027-01-02 · 版本：`0.3.54` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](OPEN-ITEMS.md)。`0.3.15` 的结果审计只记 `status=denied`，`0.3.33` 的 `message` 只写给 `status=failed`。本批给被拒绝的结果记录增加一个可选的封闭枚举字段 `reason`，回答“为什么被拒绝”；预检记录、状态/消息/审批字段与拒绝计数都不变。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `0.3.53` 的 `phase:"result"` 记录对拒绝只有 `status:"denied"` 与 `approval` | 读审计日志无法区分策略硬下限拒绝、目标规则拒绝、连续拒绝封锁、审计写失败拒绝、可读快照缺失与防御性拒绝 |
| 2 | 预检记录的 `decision` / `rule_source` / `rule_match` / `rule_matches` 不足以覆盖所有拒绝 | 拒绝可能发生在预检之后：`Read` 通过策略但路径不在可读快照（`Read denied`），预检写审计失败时根本没有成功的预检行，防御性拒绝发生在执行/准备分支；第 4 次同目标调用则由连续拒绝守卫直接拦截 |
| 3 | `status=failed` 的 `message` 故意不写给 `denied` | `denied` 结果没有原因字段，且失败消息是自由文本（工具错误串），不适合作为机器可读的原因分类 |
| 4 | 需要保持既有消费者兼容与隐私边界 | 不能记录规则全文、文件内容或工具参数；预检 schema 与结果记录既有字段语义不能被改写 |

## 二、行为

1. 仅当结果记录 `status == "denied"` 时写入 `reason` 字符串；其他状态（`ok`、`declined`、`failed`、`cancelled`、`invalid_stop`、`budget_exhausted`）不出现 `reason` 键，即使调用方误传也不写。`phase:"precheck"` 记录完全不变。
2. `reason` 是封闭集合，固定六个字面量：

   | 标签 | 含义 | 触发路径 |
   |---|---|---|
   | `base_deny` | 能力下限/策略底层拒绝 | 预检最终 `Decision::Deny`，且 `explain_call` 没有胜出目标规则（`matched` 为 `None`） |
   | `rule_deny` | 目标规则拒绝 | 预检最终 `Decision::Deny`，且 `explain_call` 返回命中的最高优先级目标规则（`matched` 为 `Some`）；具体规则仍看预检的 `rule_source` / `rule_match` / `rule_matches` |
   | `repeated_denial` | 连续拒绝封锁 | 同一 `(Kind, target)` 已拒绝 3 次后，第 4 次由连续拒绝守卫返回 `Tool denied: repeated attempts ...` |
   | `audit_failed` | 预检审计写失败导致拒绝 | `Tool denied: permission audit failed (...)` |
   | `read_unavailable` | 可读快照不可用 | `Read` 策略放行，但路径不在本次可读文件快照中，返回 `Read denied` |
   | `execution_deny` | 防御性拒绝或策略状态已不再拒绝 | 其他 `Tool denied:` 前缀的防御性拒绝，或签名为 `Tool denied` 但写入时 `explain_call` 已非 `Deny` 的兜底情形 |

3. 拒绝结果不再附加 `message`；`reason` 与 `message` 互斥地按状态出现。`approval`、`status`、拒绝计数与工具实际返回的 `Outcome` / 文本均不变。
4. `src/tools.rs` 的 `failure(msg)` 把每条拒绝错误串一次性判成 `status`、`message`、拒绝计数动作与 `DenialCause`；`Registry::finish` 用同一份判定写审计与更新计数，消除“审计算拒绝、计数算普通失败”的分叉。策略类原因在 `finish` 写入时用 `policy.explain_call(call)` 解析为 `base_deny` / `rule_deny` / `execution_deny`，其余原因直接映射为字面量。
5. `reason` 只写固定字面量，不做 `audit_clamp`，不搬运自由文本、参数、命令或结果正文；不新增 CLI 参数、环境变量、依赖或工具 schema 字段。
6. 版本升至 `0.3.54`。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` | 全部通过；Rust **154** 个单测 + **11** 个离线集成（0.3.53 为 152 + 11，新增 2 个单测并扩展 1 个既有单测） |
| 新增 Rust 单测 `denied_results_record_their_reason_without_changing_precheck` | 规则 `Read` deny 的批次写 precheck/result 各一条：result 为 `status=denied`、`approval=none`、`reason=rule_deny`、无 `message`，precheck 无 `reason`；`--share-project` 读 `missing.txt` 三次返回 `Read denied`、第四次返回连续拒绝提示，共 8 条记录，precheck 均无 `reason`，result 的 `reason` 依次为 `read_unavailable × 3` 与 `repeated_denial`，均无 `message`；基础注册表读 `ok.txt` 被 `base_deny` 拒绝，result 记录 `base_deny` |
| 新增 Rust 单测 `denied_result_reason_covers_audit_and_defense_and_only_applies_to_denied` | 直接调用 `finish`：`Tool denied` → `execution_deny`；`Tool denied: permission audit failed (denied)` → `audit_failed`；`Tool denied: future defensive refusal` → `execution_deny`；`boom` → `failed` + `message=boom` 且无 `reason`；`Declined` → `declined` 且无 `reason`；`Content` → `ok` 且无 `reason`；`Cancelled` → `cancelled` 且无 `reason` |
| 扩展单测 `result_audit_records_failure_reason` | 3 条记录：`failed` 长消息无 `reason`；`denied` + `base_deny` 有 `reason`、无 `message`；`failed` + 传入 `rule_deny` 仍不写 `reason` |
| 专项 Python rules 套件 | `python tests/rules.py` 19 项通过（0.3.53 为 18 项，新增 `test_rules_audit_records_denial_reasons`）；既有审计用例增加 precheck/ok 无 `reason` 与规则拒绝 result 的 `rule_deny` 断言 |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 **254** 项，Debug 与 Release 两轮均 `Ran 254 tests ... OK`（39.862s / 35.796s）；Rust 154 单测 + 11 集成 |
| `python scripts/coverage.py` | 门禁通过：`COVERAGE_EXIT=0`，`11035/11812 lines; required 85.0%`（**93.42%**；0.3.53 为 10835/11612 = 93.31%）；本轮 Python 44.649s |
| Release | `rcc --version` 输出 `rcc 0.3.54`；`target/release/rcc.exe` **10,813,440 字节（10.31 MiB）**（0.3.53 为 10,793,984 字节 / 10.29 MiB） |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.54`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |
| `python C:/Users/ASUS/Desktop/code/check_links.py .` | `checked 1528 local links/anchors in 202 files; broken: 0` |
| 修前红灯样本（0.3.53 基线 `728cb73`） | 在独立工作树与独立 `CARGO_TARGET_DIR` 构建 0.3.53 debug 二进制，运行新 e2e `Rules.test_rules_audit_records_denial_reasons`：0.080s 失败，`KeyError: 'reason'` 于 `self.assertEqual(records[1]['reason'], 'base_deny')`；旧结果记录只有 `status` / `approval`，没有 `reason` |

## 四、为什么不是别的做法

- **写在结果记录而不是扩展预检记录**：`audit_failed` 发生在预检写审计失败时，此时没有成功的预检记录；`read_unavailable` 只有在预检通过、进入执行后查可读快照才能知道；`execution_deny` 来自执行/准备路径的防御性拒绝。结果记录本来每次调用都会写（写失败只告警），在这里附原因能覆盖全部被拒绝结果，也不改变 0.3.17/0.3.44 已稳定的预检 schema。
- **使用独立的封闭 `reason` 而不是复用 `message`**：`message` 是给 `failed` 的截断后的自由文本错误串，`denied` 此前刻意不写 `message` 以免重复与泄露工具错误正文；拒绝原因需要机器可读、稳定、无需截断，六种标签比任何自然语言或错误串更适合消费方统计。
- **在 `failure()` 里一次判定并在 `finish` 解析策略原因**：状态、消息、原因、计数动作若分散在多个 `match` 中，很容易出现“审计说 denied、计数却按失败清除”的不一致；统一判定后 `finish` 不再重复调用 `failure(msg)`。策略原因依赖调用级规则匹配，只有 `finish` 手里有 `call` 与当前 `Policy`，因此在那里调用 `explain_call` 区分 `base_deny` / `rule_deny` / `execution_deny`。
- **只在结果侧分类，不搬运规则全文或路径**：具体规则与来源已在预检的 `rule_source` / `rule_match` / `rule_matches` 中；结果侧再复制规则模式或文件路径只会增加体积与敏感信息面，且同一原因标签跨工具可比较。
- **保留 `execution_deny` 兜底而不是强行归为策略拒绝**：若错误串以其他 `Tool denied:` 前缀出现，或写入时策略已不再判 `Deny`，硬写成 `base_deny`/`rule_deny` 会是错误事实；单独标签让极少见的防御路径仍可识别。
- **非拒绝状态完全不写 `reason`，也不会因传入而泄漏**：与 `message` 的“有值才出现”模式一致；`append_result_audit` 用 `status == "denied"` 守卫，使直接调用方也无法把原因写到成功/失败/取消记录。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/tools.rs:255` | `enum DenialCause { Policy, Repeated, AuditFailed, ReadUnavailable, Defense }` |
| `src/tools.rs:264` | `DenialCause::label(self, policy: &Policy, call: &Call) -> &'static str`：`explain_call` 决定 `rule_deny` / `base_deny` / `execution_deny`，其余变体映射固定字面量 |
| `src/tools.rs:289` | `struct Failure<'a> { status, message, counter, reason }` |
| `src/tools.rs:296` | `fn failure(msg: &str) -> Failure<'_>`：拒绝消息映射到 `denied` + 对应 `DenialCause`，`Declined` 无原因，其余 `failed` 带消息 |
| `src/tools.rs:420` | `Registry::finish`：由同一 `verdict` 取 `status`/`message`/`reason` 与计数动作，调用 `append_result_audit(..., message, reason)` |
| `src/permissions.rs:684` | `append_result_audit(path, call, status, approval, message, reason)`；`:708` 仅 `status == "denied"` 且有 `reason` 时写 `record["reason"]` |
| `src/permissions.rs:1470` | 单测 `result_audit_records_failure_reason` 扩展为三条记录并断言 `reason` 仅出现在 denied |
| `src/tools.rs:1502` | 单测 `denied_results_record_their_reason_without_changing_precheck` |
| `src/tools.rs:1616` | 单测 `denied_result_reason_covers_audit_and_defense_and_only_applies_to_denied` |
| `tests/rules.py:231` | 既有审计用例增加 precheck/ok 无 `reason`、规则拒绝 result `rule_deny` 断言 |
| `tests/rules.py:388` | 新增 e2e `test_rules_audit_records_denial_reasons` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.53` → `0.3.54`；`THIRD-PARTY.md` 头行重新生成 |
| `docs/56-permission-result-audit.md`、`docs/74-audit-failure-message.md`、`docs/85-rule-hit-enumeration.md`、`docs/23-permission-kernel.md`、`docs/OPEN-ITEMS.md` | 同步 `reason` 结果字段与 PERM-03 剩余项 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；Rust 单测 154、离线集成 11。
- `phase:"result"` 且 `status:"denied"` 的记录必有封闭集合内的 `reason` 字面量之一；结果记录其他状态与所有 `phase:"precheck"` 记录不得出现 `reason`；`denied` 结果仍不带 `message`，`status` / `approval` / 拒绝计数语义不变。
- 规则拒绝为 `rule_deny`，策略底层拒绝为 `base_deny`，连续拒绝封锁为 `repeated_denial`，预检审计失败为 `audit_failed`，可读快照缺失为 `read_unavailable`，防御性兜底为 `execution_deny`；e2e 与单测均覆盖。
- `python scripts/verify.py` 退出 0：Python 12 个文件 254 项，Debug 与 Release 两轮通过；`python scripts/coverage.py` 通过 85% 门禁，本批 11035/11812 = 93.42%。
- Release `rcc --version` 为 `rcc 0.3.54`；`THIRD-PARTY.md` 头行已同步且 `--check` 通过；链接检查 0 断链。

## 七、已知边界

- `reason` 只出现在 `phase:"result"` 且 `status == "denied"` 的记录；`declined`、`cancelled`、`failed`、`budget_exhausted`、`invalid_stop` 与 `ok` 均无此字段。`failed` 的 `message` 规则（0.3.33）完全不变，`denied` 仍不写 `message`。
- 本批不改变预检记录：`rule_source` / `rule_match` / `rule_matches` 仍按原有语义写；`rule_deny` 只说明“命中了目标规则并拒绝”，具体规则、来源与顺序要看预检记录。`base_deny` 表示 `explain_call` 在策略底层已判 `Deny` 并早退（`matched` 为 `None`），即使语法上存在命中规则，预检的 `rule_matches` 仍可能列出它们。
- `execution_deny` 是防御性兜底标签：其他 `Tool denied:` 前缀，或标签为 `Tool denied` 但写入时 `explain_call` 已不再是 `Deny`。正常策略快照下未见此路径，单测通过直接调用 `finish` 覆盖分类，不做跨进程审计格式版本约定。
- `read_unavailable` 当前只对应 `Read` 的 `Read denied`；`Glob` / `Grep` 的逐路径过滤不是调用级拒绝，不写入 `reason`。`Skill` 缺少技能时按既有映射是 `status=failed`（`Skill denied` 消息、无 `reason`），本批不改其状态。
- 预检审计写失败与结果审计写失败仍按既有规则处理：预检失败 fail-closed 返回拒绝；结果记录写失败只打印 `Permission audit result failed` 且无法补写 `reason`。`audit_failed` 只有在预检失败后结果记录仍能成功写入（例如瞬时恢复）或直接调用 `finish` 时才可见；e2e 未单独构造该瞬时恢复场景。
- 仅本地 Windows 11 x86_64 MSVC 实测；Unix 执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。审计锁、轮转与多代备份行为未修改。