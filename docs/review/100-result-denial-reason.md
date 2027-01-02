# 100 · 拒绝结果原因入审计复核

日期：2027-01-02 · 版本：`0.3.54` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md) · 设计稿：[95 · 拒绝结果的原因入审计](../95-result-denial-reason.md)

## 一、范围

- 目标：在权限审计的 `phase:"result"` 记录上，为 `status:"denied"` 增加封闭枚举 `reason`，区分策略底层拒绝、目标规则拒绝、连续拒绝封锁、预检审计写失败、可读快照缺失与防御性拒绝；预检记录、结果状态的 `status` / `approval` / `message` 语义与拒绝计数保持不变。
- 基线：`master` `728cb73`（`0.3.53`）；开发分支 `feat/0.3.54`。
- 生产改动：`src/tools.rs`（`DenialCause`、`Failure`、`failure()`、`Registry::finish`）、`src/permissions.rs`（`append_result_audit` 增加 `reason` 参数与写入守卫）；版本文件 `Cargo.toml` / `Cargo.lock` 升至 `0.3.54`；`THIRD-PARTY.md` 头行重新生成。
- 测试改动：`src/tools.rs` 新增 2 个单测、`src/permissions.rs` 扩展 1 个单测、`tests/rules.py` 扩展既有审计用例并新增 1 个 e2e。
- 文档改动：新增 `docs/95-result-denial-reason.md` 与本复核；同步 `docs/56`、`docs/74`、`docs/85`、`docs/23`、`docs/OPEN-ITEMS.md`及 README / 导航 / 验收索引。
- 本批规模：Rust 单测 152 → **154** + 离线集成 11，Python 253 → **254**（12 个文件），合计 416 → **419**。

## 二、修前失败样本

在 0.3.54 代码合入前，用 `0.3.53` 基线 `728cb73` 创建干净的分离工作树与独立 `CARGO_TARGET_DIR` 构建 debug `rcc`，运行新增 e2e `Rules.test_rules_audit_records_denial_reasons`：

- 结果：`Ran 1 test in 0.080s`、`FAILED (errors=1)`。
- 错误：`KeyError: 'reason'`，发生在 `tests/rules.py:402` 的 `self.assertEqual(records[1]['reason'], 'base_deny')`。
- 现象：0.3.53 的规则拒绝结果记录只有 `status:"denied"` 与 `approval`，没有 `reason` 键；同一用例在 0.3.54 代码上通过。

渲染后样本：`KeyError: 'reason'`（`tests/rules.py:402`）。

## 三、风险与决策

1. **只在结果记录写、只对 denied 写**：`append_result_audit` 用 `status == "denied"` 守卫，避免直接调用方或未来调用把 `reason` 写到 `failed` / `ok` / `cancelled` 等状态；`precheck` 记录不调用该函数，schema 不变。`denied` 仍不写 `message`，因此不新增自由文本或截断需求。
2. **原因权限与计数同源**：拒绝错误串只在 `failure(msg)` 中解析一次，`Registry::finish` 用同一个 `verdict` 生成 `status` / `message`、取 `reason` 并执行 `Record` / `Retain` / `Clear` 计数动作；避免审计分类与代价计数分叉，例如把 `AuditFailed` 从计数中漏清或把 `Repeated` 错误清零。既有状态与计数测试全部保持通过。
3. **策略原因在 `finish` 解析而不是硬编码在消息里**：`DenialCause::label` 调用 `policy.explain_call(call)`：最终非 `Deny` → `execution_deny`；`matched` 为 `Some` → `rule_deny`；否则 `base_deny`。这样 `base_deny` 与 `rule_deny` 取决于实际胜出的规则，而不是看错误串猜测；若策略状态在预检后变化，也不会虚报规则拒绝。
4. **保留 `execution_deny` 兜底**：其他 `Tool denied:` 前缀与“标签为 `Tool denied` 但 `explain_call` 已非 `Deny`”统一归为 `execution_deny`，不强行归入 `base_deny` 或 `rule_deny`；测试直接调用 `finish` 覆盖防御性消息，避免假设所有防御路径都能从 CLI 触发。
5. **隐私与兼容性**：`reason` 仅是六个固定字面量，不写规则模式、文件路径、参数、命令或输出，因此不做 `audit_clamp`；`status` / `approval` 与工具返回文本不变；新增键只在 denied result 出现，旧消费者按未知可选键忽略即可。
6. **审计写失败边界**：预检审计写失败仍 fail-closed 返回拒绝；结果记录写失败仍只打印 `Permission audit result failed`。若预检失败后结果审计也写失败，则日志中不会有 `reason=audit_failed` 的结果行；`audit_failed` 标签仅在结果记录能写入（如瞬时恢复）或直接调用 `finish` 时可见。该边界已明确写入设计稿并在本机未做 e2e 构造。
7. **文档与交付同步**：版本升至 `0.3.54`，`THIRD-PARTY.md` 重新生成并通过 `--check`；设计稿 95、复核 100、相关既有文档与 README 同步本批字段与剩余边界；本批不新增依赖、CLI 参数、环境变量或配置项。

## 四、实现期修正

- **e2e 测试构造修正**：新增拒绝原因用例第一版在构造后续请求时调用 `frame("Read", ..., index=i)`，把工具调用顶层 `index` 也改成了 `i`，第二次请求触发 `ProtocolError: invalid or incomplete model response`。改为 `{**frame("Read", dict(file_path="missing.txt")), "id": f"m{i}"}`，只覆盖调用 `id` 而保留顶层 `index: 0`；这是测试代码修正，不涉及生产逻辑。
- **无生产逻辑失败需要回改**：初次实现后专项 Rust 测试与 `tests/rules.py` 即通过；后续全量门禁未发现生产代码缺陷。
- **生成文件与清理**：`THIRD-PARTY.md` 头行由 `python scripts/third_party.py` 重新生成；修前红灯用的独立工作树与临时构建目录已清理，主工作树未混入基线构建产物。

## 五、结果

| 检查 | 结果 |
|---|---|
| `cargo fmt --check` | 通过（`FMT_EXIT=0`） |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过（`CLIPPY_EXIT=0`） |
| `cargo test --locked` | 通过（`TEST_EXIT=0`）；Rust **154** 单测 + **11** 离线集成 |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 **254** 项，Debug `Ran 254 tests in 39.862s ... OK`、Release `Ran 254 tests in 35.796s ... OK` |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；`11035/11812 lines; required 85.0%` → **93.42%**（0.3.53：10835/11612 = 93.31%）；Python 轮 44.649s OK |
| Release 二进制 | `rcc --version` → `rcc 0.3.54`；`target/release/rcc.exe` **10,813,440 字节（10.31 MiB）**（0.3.53：10,793,984 字节 / 10.29 MiB） |
| `python scripts/third_party.py --check` | 通过（`THIRD_EXIT=0`）；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |
| 链接检查 | `python C:/Users/ASUS/Desktop/code/check_links.py .` → `checked 1528 local links/anchors in 202 files; broken: 0` |
| 新增/扩展测试 | 新增 Rust 单测 `denied_results_record_their_reason_without_changing_precheck`、`denied_result_reason_covers_audit_and_defense_and_only_applies_to_denied`；扩展 `result_audit_records_failure_reason`；新增 e2e `test_rules_audit_records_denial_reasons`（`tests/rules.py:388`），并扩展现有审计用例 |

## 六、未实测与边界

- **Windows 本地实测**：仅 Windows 11 x86_64 MSVC；Unix 共用同一 Rust 实现与跨平台 Python 用例，本机未原生跑 Unix。
- **`audit_failed` 无端到端故障注入**：e2e 未构造“预检审计写失败但结果审计写成功”的瞬时恢复；该标签由直接调用 `finish` 的单测与映射分支覆盖，实际若两次写都失败则按既有行为只有拒绝结果与 stderr 告警，没有结果审计行。
- **`execution_deny` 生产路径未自然触发**：正常 CLI 流程未观察到其他 `Tool denied:` 前缀或策略突变；分类由 `finish` 单测中的合成消息覆盖，不宣称已枚举所有防御分支。
- **不改预检与具体规则**：`reason=rule_deny` 不携带具体规则、来源或模式，需要时看同次调用的预检 `rule_source` / `rule_match` / `rule_matches`；`base_deny` 是 `explain_call` 底层早退，不表示 `rule_matches` 必为空。
- **其他状态与其他工具边界**：`declined` / `failed` / `cancelled` / `invalid_stop` / `budget_exhausted` / `ok` 均不写 `reason`；`Read denied` 专属 `read_unavailable`，`Glob` / `Grep` 的逐路径过滤不是调用级拒绝；缺技能的 `Skill denied` 仍按既有映射为 `failed`，不进入拒绝原因集合。
- **未做跨进程格式兼容性测试与审计存储压力测试**：未新增 schema/version 字段，仅保证可选键追加；审计锁、轮转、多代备份未改动，除既有全套测试外未额外做并发写或故障注入压力测试。