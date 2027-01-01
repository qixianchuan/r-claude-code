# 88 · 项目规则自动发现复核

日期：2027-01-01 · 版本：`0.3.43` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[84 · 项目规则 deny-only 自动发现](../84-project-rules-auto-discovery.md)、[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)。

## 一、范围

`src/permissions.rs`（`load_project_auto` / `load_project_auto_from`、`registry()` merge 段接线、3 个新单测）、`src/repl.rs`（启动急切校验，`--trust-rules` 存在时跳过）、`src/main.rs`（`--root` 帮助文本）、`tests/rules.py`（e2e `test_project_rules_auto_discovered_deny_only` 与 `test_chat_trust_rules_allows_allow_rules`）、`Cargo.toml` / `Cargo.lock` 版本 `0.3.43`。判定内核（Deny > Ask > Allow、CLI 硬下限、来源审计）与显式 `--trust-rules` 语义不变。

## 二、修前失败样本

`0.3.42` 上 `--root` 运行完全不读 `DIR/.rcc/rules.json`：e2e 场景①（deny `Read secret.txt`）secret 被模型读走；场景②（文件含 allow）静默不生效——不报错也不跳确认；场景④（`RCC_NO_PROJECT_RULES=2`）非法值被无视、进程正常联网。新 e2e 的四段中①②④在修前失败，③（开关跳过 = 无规则）修前修后相同。

## 三、风险与决策

1. **风险：隐式加载扩权。** 自动发现若支持 allow 会在用户不知情时跳过六位确认。决策：deny-only——发现路径解析后任何非 Deny 决策即拒绝启动；扩权必须显式 `--trust-rules`。
2. **风险：deny-only 校验误伤显式信任。** `--trust-rules DIR` 指向同一文件时先跑自动发现会把 allow 误拒。决策：`rules_dir` 已给出时整体跳过自动发现，显式信任完整接管。
3. **风险：环境变量语义发散。** 决策：与 `RCC_NO_USER_RULES` 对称——`1` 跳过、`0`/缺省保持、其它值联网前退出码 2（与有无 `--root` 无关）。
4. **决策：入口急切校验。** 仿用户规则先例在 `repl` 启动时校验，规则错误不拖到第一次工具调用。

## 四、实现期修正

- 门禁首跑 fmt 失败：两处新签名误写 `Result<Self, 'static str>`（缺 `&`）；`std::env::var(...).as_deref()` 得到的 `Result<&str, &VarError>` 不能直接 `| VarError` 分支，改为显式嵌套 `match`。
- `project_rules_auto_yields_to_explicit_trust` 首版断言预期 `Ask`，引擎实际返回 `Allow`——显式信任下项目 allow 在已授权能力内把 Ask 抬为 Allow 是既有设计（`--allow-shell` base=Ask + 项目 allow 命中；`cli_and_project_rules_merge_with_most_restrictive_decision` 先例同证）。改测试预期为 `Allow`，并补无 `--trust-rules` 时同一文件被拒的反向断言。
- code review 发现：`repl` 入口提前跑了自动发现校验，但没有像 `registry()` 那样在 `--trust-rules` 存在时跳过；探针实录 `rcc chat --root R --allow-shell --trust-rules R` 对含 Shell allow 的项目规则退出码 2（stderr `Implicit .rcc/rules.json only supports deny rules`），`-p` 同参通过。修复：`repl.rs` 用 `if !options.iter().any(|s| s == "--trust-rules")` 包住 `Rules::load_project_auto`；新增 e2e `test_chat_trust_rules_allows_allow_rules`（有信任退出码 0、无信任退出码 2 且请求数 0）。

## 五、结果

- `python scripts/verify.py`：格式、严格 Clippy、Rust 测试全部通过；Debug 与 Release 两轮 Python 套件各 `Ran 239 tests ... OK`。
- Rust **138 单测**（+3：三个自动发现单测）+ **11** 离线集成 = **149**；Python **239**（+2：`test_project_rules_auto_discovered_deny_only` 与 `test_chat_trust_rules_allows_allow_rules`），合计 **388**。
- `python scripts/coverage.py`：LLVM 行覆盖 **9958/10711 = 92.97%**（门禁 85%）。
- Release `rcc 0.3.43`，**10,717,696 字节（10.22 MiB）**（`0.3.42` 为 10,833,920）。

## 六、未实测与边界

- 自动发现不向上遍历父目录，只看 `--root` 根下的 `.rcc/rules.json`；无 `--root` 不发现。
- 显式信任下的 allow 跳确认语义由既有 e2e 覆盖，本批仅补反向断言（无信任时拒绝）。
- `doctor` 与 `lib.rs` 直跑路径未接入自动发现；真实模型端到端未跑。
- POSIX 路径（e2e 无平台分支）由 GitHub Actions 回归。
