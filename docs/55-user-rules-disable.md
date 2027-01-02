# 55 · 用户规则禁用开关 `RCC_NO_USER_RULES`（PERM-03 第一批）

日期：2026-12-31 · 版本：`0.3.14` · 平台：Windows x86_64 MSVC（实测）

> 后续变更：`0.3.55` 起同一用户问题内支持按精确调用的 `allow-always` 审批记忆（[96](96-allow-always-approval.md)）；本文保留 `0.3.14` 快照。

对应 [OPEN-ITEMS](OPEN-ITEMS.md) 的 **PERM-03** 剩余项“用户规则禁用开关”。此前用户级 `~/.rcc/rules.json`（Windows 为 `%LOCALAPPDATA%\.rcc\rules.json`）会被自动读取并合并，无法在不移动/删除文件的情况下临时禁用，也无法在脚本/测试中明确验证无用户规则配置。

## 行为

- `Rules::load_user()` 读取环境变量 `RCC_NO_USER_RULES`：
  - 未设置或 `"0"`：保持原行为，读取并校验用户规则；
  - `"1"`：直接返回空规则（`Rules::default()`），**不访问 `~/.rcc`、不读取/校验 `rules.json`**；
  - 其他值（如 `"2"`、`"true"`、带空白）：返回 `RCC_NO_USER_RULES must be 0 or 1`，CLI 在联网前退出码 2。
- 只影响用户级规则；`--rules FILE`、`--trust-rules DIR`、CLI 授权硬下限与 Deny > Ask > Allow 合并顺序不变。
- `Rules::load_user_from(home)` 不变（直接按指定 home 读取，供单测/未来替代路径复用）。
- `USAGE` 在用户级规则说明后增加：`set RCC_NO_USER_RULES=1 to skip it (0/1; other values rejected before any model request)`。

## 为什么不是别的做法

- **不改合并逻辑**：只在加载入口短路；规则来源优先级/最严格合并/审计等既有语义保持不变。
- **`1` 时短路不校验**：用户显式禁用用户规则，不应因被禁用的源损坏或超限而阻塞启动；非法开关值则 fail-closed，与 `RCC_NO_RCC` 一致。
- **不做命令行 flag**：环境变量与 `RCC_NO_RCC`、`RCC_LOG`、`RCC_INCLUDE_USAGE` 等现有开关一致，无需改动所有子命令参数解析和 `--resume` 组合限制。
- **不持久化**：仅当前进程/子进程有效，不写配置文件。

## 实现位置

| 文件 | 内容 | 入口/符号 |
|---|---|---|
| `src/permissions.rs` | `Rules::load_user()` 读取并校验 `RCC_NO_USER_RULES`；为 `"1"` 时返回空规则，非法值返回静态错误 | `Rules::load_user`(229-243) |
| `src/main.rs` | `USAGE` 增加 `RCC_NO_USER_RULES=1` 说明 | `USAGE`(453) |
| `tests/rules.py` | 新增 `test_user_rules_disable_switch`：禁用后 deny 不拦截、非法用户规则被跳过、非法开关值退出码 2 且零请求 | `test_user_rules_disable_switch` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.13` → `0.3.14`（纯数字递增） | — |

## 测试与验收

- `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Python 新增 1 项（`tests/rules.py`，rules 共 10 项）：
  - `test_user_rules_disable_switch`：用户规则 deny `secret.txt`，设置 `RCC_NO_USER_RULES=1` 后 `rcc -p run --root ... --share-project` 的 Read 结果返回 `hidden`；把用户规则写成非法 JSON 仍退出码 0 且发出 1 次模型请求；设置 `RCC_NO_USER_RULES=2` 退出码 2、stderr 含 `RCC_NO_USER_RULES must be 0 or 1`、零模型请求。
  - 既有 `test_user_rules_auto_load_and_invalid_fails_before_network` 等全部 rules 测试通过。
- `scripts/verify.py` Debug 与 Release 双通过：Rust **108 单测 + 11 离线集成 = 119**，Python 各 **215**，合计 **334**；Python inventory：`edit32 hooks12 mcp9 mcp_stdio10 network40 providers16 rules10 search6 session46 shell9 skills19 subagent6`。
- `scripts/coverage.py` 门限通过：**8216/8870 = 92.63%**（`0.3.13` 为 8209/8863 = 92.62%；`permissions.rs` 1254 行/31 未覆盖 = 97.53%）。
- Release `cargo build --release --offline --locked` 通过，`rcc --version` = `0.3.14`，`rcc.exe` **10,780,672 字节（10.28 MB）**（`0.3.13` 10,727,936 字节，+52,736 / +0.49%）。
- 真实模型：验收受外部条件阻塞（HTTP 429/403），凭据与采购信息不入库；最近真实通过记录仍为 OpenAI 协议 `0.3.2` 的 8/8。

## 已知边界（PERM-03 残留）

- `RCC_NO_USER_RULES=1` 显式关闭用户级 deny/ask，用户需确认安全预期；CLI 授权硬下限与 CLI/项目规则仍生效。
- 开关每次 `Rules::load_user()` 读取；运行中修改父进程环境不影响已启动进程；工具子进程会继承环境变量。
- 仅精确接受缺省/`0`/`1`；`true`/空白等值 fail-closed。
- PERM-03 其余项（隐式项目规则自动发现、`allow-always` 交互记忆、规则命中来源/审批结果/执行结果审计、审计轮转/跨进程锁、跨会话信任持久化、Read deny 扩大为 Glob/Grep 过滤、Shell 语法解析、Mcp 参数匹配、规则文件每条问题重读）仍未实现。
