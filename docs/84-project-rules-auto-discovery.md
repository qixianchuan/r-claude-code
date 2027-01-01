# 84 · 项目规则 deny-only 自动发现

日期：2027-01-01 · 版本：`0.3.43` · 平台：Windows 11 x86_64 MSVC（本地实测）

[OPEN-ITEMS](OPEN-ITEMS.md) 的 PERM-03 列出的第一个缺口是「隐式项目规则自动发现」：`--trust-rules DIR` 需要显式传入，`--root` 运行时即便项目里放着 `DIR/.rcc/rules.json` 也不会生效。本批补上 deny-only 的自动发现——`--root` 自动读取 `DIR/.rcc/rules.json`，发现路径只接受 deny 规则，allow/ask 必须显式 `--trust-rules`；隐式加载不得未经确认扩权。

## 一、问题

| # | 现象（`0.3.42`） | 后果 |
|---|---|---|
| 1 | `--root` 运行不读取 `DIR/.rcc/rules.json` | 项目想声明「这些文件别碰」必须依赖每个使用者记得传 `--trust-rules` |
| 2 | 显式信任是唯一的项目规则加载路径 | 新克隆的仓库没有「已被信任」的事实，用户无法低成本拿到只读的 deny 保护 |

## 二、行为

1. `--root DIR` 时自动发现 `DIR/.rcc/rules.json`：缺 `.rcc` 目录或缺 `rules.json` 视为无规则（非错误）；`.rcc` 或文件为符号链接/类型不符、读取失败、超过 16 KiB 在启动时拒绝。
2. deny-only：发现路径解析出的任何 `allow`/`ask` 决策都报 `Implicit .rcc/rules.json only supports deny rules`（启动失败，CLI 退出码 2）——allow/ask 必须显式 `--trust-rules DIR`。
3. 显式信任接管：传了 `--trust-rules DIR` 时整体跳过自动发现，显式信任文件的完整语义（含 allow/ask）照旧；`--rules FILE`、用户规则与项目规则照常合并，Deny > Ask > Allow 与 CLI 硬下限不变。
4. `RCC_NO_PROJECT_RULES=1` 跳过发现（不访问/校验该文件），`0`/缺省保持发现，其它值一律 `RCC_NO_PROJECT_RULES must be 0 or 1`（与有无 `--root` 无关，联网前退出码 2）。
5. 接线：`registry()` 在 `--rules` 合并之后、`--trust-rules` 之前追加发现规则；`repl.rs` 启动时急切校验（仿用户规则 `Rules::load_user()?` 先例），传了 `--trust-rules` 时跳过自动发现（与 `registry()` 一致），规则错误不拖到第一次工具调用。命中来源审计显示 `rule_source=project`，与显式信任同源。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| 单测 `project_rules_auto_discovery_is_deny_only` | 缺 `.rcc` → 0 规则；有 `.rcc` 无 `rules.json` → 0 规则；deny `Read secret.txt` + deny `Shell rm *` → 2 条全 `Deny` 且 `source == RuleSource::Project`；`allow`/`ask` → Err `Implicit .rcc/rules.json only supports deny rules`；非法 JSON → `Invalid rules file`；超限 → `.rcc/rules.json exceeds 16 KiB`；`.rcc` 是普通文件 → `Invalid .rcc directory for rules` |
| 单测 `project_rules_auto_wires_into_registry` | `--root` + `--share-project`（无信任）→ `ok.txt` = Allow、`secret.txt` = Deny，`readonly_child` 同 Deny（子代理继承） |
| 单测 `project_rules_auto_yields_to_explicit_trust` | 无 `--trust-rules` 时同一含 allow 的文件被拒（`only supports deny rules`）；带 `--allow-shell --trust-rules` 后 registry 通过且 Shell = `Allow`（显式信任下项目 allow 在已授权能力内把 Ask 抬为 Allow 是既有设计） |
| e2e `test_project_rules_auto_discovered_deny_only` | ①deny `Read secret.txt` + `--root --share-project` → `Tool denied`、答案正常；②改 allow → 退出码 2 且 stderr 含 `only supports deny rules`、模型请求数 0；③`RCC_NO_PROJECT_RULES=1` → secret 可读；④`=2` → 退出码 2 且含 `RCC_NO_PROJECT_RULES must be 0 or 1`、请求数 0 |
| e2e `test_chat_trust_rules_allows_allow_rules` | `rcc chat --no-save --root DIR --allow-shell --trust-rules DIR`（含 allow 的项目规则）→ 退出码 0、模型请求数 0；缺 `--trust-rules` → 退出码 2 且 stderr 含 `only supports deny rules`、请求数 0 |

首败记录：`project_rules_auto_yields_to_explicit_trust` 首版断言预期 `Ask`，`cargo test` 实际得 `Allow`（`panicked at src/permissions.rs:2013:9: assertion left==right failed: left Allow, right Ask`）。定性为测试预期误写而非实现 bug：`--allow-shell`（base=Ask）+ 显式信任项目 allow 命中 → `Allow`，与既有先例 `cli_and_project_rules_merge_with_most_restrictive_decision` 及 README「项目 allow 在已授权能力内可跳过确认」一致。改为预期 `Allow` 并补无信任时的反向断言。

## 四、为什么不是别的做法

- **自动发现支持 allow/ask**：隐式加载会在用户不知情时跳过六位确认（allow 的既有语义），违背「规则文件是显式可信输入」的边界；deny-only 让自动发现只收紧、不放松。
- **`--trust-rules` 与自动发现叠加生效**：显式信任存在时若仍跑 deny-only 校验，同一文件的 allow 会被误拒；跳过发现让显式信任完整接管。
- **只在 `registry()` 延迟校验**：`chat` 启动即失败优于第一次工具调用才失败（用户规则先例同样在 `repl` 急切校验）。
- **另起一套开关语义**：`RCC_NO_PROJECT_RULES` 与用户侧 `RCC_NO_USER_RULES` 对称（`1` 跳过、`0`/缺省保持、其它值联网前失败闭合），降低记忆成本；不引入新的配置文件或交互确认。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/permissions.rs` | `load_project_auto` / `load_project_auto_from`；`registry()` merge 段接线（`--rules` 之后、`--trust-rules` 之前）；单测 `project_rules_auto_discovery_is_deny_only` / `project_rules_auto_wires_into_registry` / `project_rules_auto_yields_to_explicit_trust` |
| `src/repl.rs` | 启动急切校验：提取 `--root` 后调用 `Rules::load_project_auto(root.as_deref())?`；`--trust-rules` 存在时跳过（与 `registry()` 守卫一致） |
| `src/main.rs` | `--root` 帮助文本补 deny-only 自动发现与开关说明 |
| `tests/rules.py` | e2e `test_project_rules_auto_discovered_deny_only`（deny 生效 / allow 拒绝 / 开关跳过 / 非法值拒绝四段）与 `test_chat_trust_rules_allows_allow_rules`（chat 入口在 `--trust-rules` 下加载含 allow 的项目规则、无信任时启动即拒） |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.42` → `0.3.43` |

## 六、验收条件

- `--root` 运行自动发现 `DIR/.rcc/rules.json`：deny 生效且来源为 `project`；allow/ask 在发现路径被拒；显式信任接管发现。
- `RCC_NO_PROJECT_RULES` 开关语义与非法值失败闭合均在联网前生效；链接/类型不符/超限启动即拒。
- 每轮门禁：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、Debug 与 Release 两轮 Python 套件、覆盖率门禁。结果记在[复核](review/88-project-rules-auto-discovery.md)。

## 七、已知边界

- 自动发现只在 `--root` 根下找 `.rcc/rules.json`，不向上遍历父目录；无 `--root` 不发现。
- 发现路径的 allow/ask 永远拒绝；显式信任下的 allow 跳确认语义由既有 e2e 覆盖（[31](31-project-rules.md)）。
- `doctor` 子命令与 `lib.rs` 直跑路径本批未接入自动发现（仅 `registry()` 与 `chat` 入口）。
- `--resume` 不接受额外选项，自动发现不参与恢复路径；POSIX 行为由 GitHub Actions 回归；真实模型端到端未跑。
