# 33 · 用户级权限规则文件（PERM-03 续）

日期：2026-12-30 · 版本：`0.2.12` · 平台：Windows x86_64 MSVC（实测）

> 后续变更：`0.3.55` 起同一用户问题内支持按精确调用的 `allow-always` 审批记忆（[96](96-allow-always-approval.md)）；本文保留 `0.2.12` 快照。

对应 [31 · 项目权限规则文件](31-project-rules.md) 的后续：权限规则来源从“CLI `--rules` + 显式项目 `--trust-rules`”扩展到**用户级规则文件** `~/.rcc/rules.json`。用户级规则自动发现，但仍需严格校验、沿用 CLI 授权硬下限与 **Deny > Ask > Allow**。

## 路径与加载

- Windows：`%LOCALAPPDATA%\.rcc\rules.json`；Unix：`$HOME/.rcc/rules.json`（与 `sessions`、`checkpoints` 同一 `.rcc` 用户状态目录）。
- 环境变量缺失或不是绝对路径：视为没有用户规则（不报错）。
- `.rcc` 目录不存在，或 `.rcc/rules.json` 不存在：视为没有用户规则（不报错）。
- `.rcc` 必须是非链接/非重解析点的真实目录；`rules.json` 必须是非链接/非重解析点的真实普通文件；否则启动报错。
- 文件大小、格式与条数限制同 CLI/项目规则：严格 JSON、≤16 KiB、1..64 条、未知字段拒绝、`ask` 仅支持 `Edit`/`Write`/`Shell`/`Mcp`；无效用户规则文件在联网前报错（CLI 退出码 2；`chat` 在启动时预校验失败）。
- 自动发现仅限用户状态目录，不扫描当前目录、父目录或项目规则。
- `0.3.14` 起设置 `RCC_NO_USER_RULES=1` 可跳过用户级规则（不访问/校验 `~/.rcc/rules.json`）；缺省或 `0` 保持原行为，其它值启动报错 `RCC_NO_USER_RULES must be 0 or 1`，详见 [55 · 用户规则禁用开关](55-user-rules-disable.md)。

## 合并与优先级

三个来源合并到同一 `target_rules`：

1. 用户级 `~/.rcc/rules.json`（自动，如存在）
2. CLI `--rules FILE`（显式）
3. 项目 `--trust-rules DIR` 的 `DIR/.rcc/rules.json`（显式信任）

合并后仍按 **Deny > Ask > Allow** 取最严格结果；`Policy::decide(kind)` 的 CLI 授权仍是硬下限，用户/项目规则不能打开 CLI 未授予的工具。用户级 `allow` 在已授权能力内可跳过 `Edit`/`Write`/`Shell`/`Mcp` 的六位确认（仍显示预览），因此用户状态目录必须保持仅当前用户可写。`Glob`/`Grep` 逐实际候选文件路径过滤（`0.2.9`）同样作用于合并后规则。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/permissions.rs` | `Rules::load_user` / `load_user_from`、状态目录解析、缺失即空、链接/类型/大小校验；注册表合并用户 + CLI + 项目规则 | `load_user`(222)、`load_user_from`(229)、`user_state_home`(321)、`registry` 合并(479) |
| `src/repl.rs` | `chat` 启动时预校验用户规则，避免首个问题才失败 | 146 |
| `src/main.rs` | USAGE 说明用户级规则自动加载与合并优先级 | `--rules`/`--trust-rules` 说明之后 |

## 测试与验收

- Rust 新增 1 项单测 `user_rules_load_from_state_home`：`.rcc` 不存在 → 空规则；`.rcc` 存在但无 `rules.json` → 空规则；合法文件 → 1 条规则；非法 JSON → `Invalid rules file`；超过 16 KiB → `User rules file exceeds 16 KiB`；`.rcc` 非目录 → `Invalid user rules directory`。
- Python `tests/rules.py` 新增 1 项 `test_user_rules_auto_load_and_invalid_fails_before_network`：在临时 `LOCALAPPDATA/.rcc/rules.json` 写入 `Read deny secret.txt`，不传 `--rules` 时 Read secret 返回 `Tool denied`、Read ok 返回内容；随后写入非法 JSON，CLI 退出码 2 且无网络请求。
- 全量：Rust **85**（74 单测 + 11 离线集成）+ Python **182** = **267** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 182 项 Python）。
- LLVM 行覆盖 **6295/6851 = 91.88%**（门限 85%）。
- Release `rcc 0.2.12`，10,308,096 字节（9.83 MB）。

## 已知边界（PERM-03 剩余）

- 仍不支持隐式项目级规则自动发现（项目来源仍需 `--trust-rules DIR`）、`allow-always` 交互记忆、规则命中审计日志或跨会话信任持久化。
- 用户级规则无图形管理界面；`0.3.14` 已提供 `RCC_NO_USER_RULES=1` 环境变量禁用开关（见 [55](55-user-rules-disable.md)），如规则无效且未禁用仍会导致启动失败而非忽略。
- 不解析 Shell 语法，不将 `Read` 路径 deny 自动扩展为 Glob/Grep 过滤；`Mcp` 规则匹配工具名，`0.3.58` 起可带 `arguments` 按参数约束（见 [99](99-mcp-argument-rules.md)）。
- 三个来源各自最多 64 条，合并后最多 192 条；无跨来源去重、冲突诊断或来源标签。
- 用户级规则文件在每个问题重建注册表时重新读取，无热重载提示或 TOCTOU 防护。
