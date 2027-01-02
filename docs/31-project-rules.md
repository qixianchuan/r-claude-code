# 31 · 项目权限规则文件（PERM-03 第一批）

日期：2026-12-30 · 版本：`0.2.10` · 平台：Windows x86_64 MSVC（实测）

> 后续变更：`0.2.12` 追加用户级 `~/.rcc/rules.json` 自动加载，见 [33 · 用户级权限规则文件](33-user-rules.md)；`0.3.55` 起同一用户问题内支持按精确调用的 `allow-always` 审批记忆（非跨会话持久化，见 [96](96-allow-always-approval.md)）；本文保留 `0.2.10` 项目来源快照。

在 `--rules FILE` 显式规则文件之上，新增**显式信任的项目规则目录** `--trust-rules DIR`：从 `DIR/.rcc/rules.json` 加载规则，与 `--rules FILE` 合并，仍遵守 CLI 授权硬下限和 **Deny > Ask > Allow**。

## 用法

```powershell
# 显式信任某项目目录的 .rcc/rules.json
.\target\release\rcc.exe -p "整理项目" --root . --share-project --trust-rules .
.\target\release\rcc.exe -p "跑检查" --root . --allow-shell --trust-rules . --rules .\extra-rules.json
.\target\release\rcc.exe chat --root . --allow-edit notes.txt --trust-rules .
```

`DIR/.rcc/rules.json` 的格式、大小与条数限制与 `--rules FILE` 完全一致（严格 JSON、≤16 KiB、1..64 条、未知字段拒绝、`ask` 仅支持 `Edit`/`Write`/`Shell`/`Mcp`），并额外检查目录安全：

- `DIR/.rcc` 必须是真实目录，拒绝符号链接 / Windows 重解析点；
- `DIR/.rcc/rules.json` 必须是真实普通文件，拒绝符号链接 / 重解析点；
- 缺失目录或文件、类型不符、超过 16 KiB、非法 JSON 等在启动阶段直接报错（CLI 退出码 2 / `chat` 启动失败），不会进入网络请求；
- `--trust-rules` 只能出现一次，重复参数按用法错误拒绝。

## 与 `--rules` 的合并规则

- 两个来源的 `target_rules` 合并到同一策略中，不设来源特权：对同一调用同时命中时仍按 **Deny > Ask > Allow** 取最严格结果；因此项目规则不能把 CLI 规则里的 `Deny`/`Ask` 放宽。
- 两者都受 `Policy::decide(kind)` 的 CLI 授权硬下限约束：CLI 未授予的文件/Shell/子代理/MCP 能力，项目规则不能打开。
- `--trust-rules` 是**显式信任入口**：只在命令行明确传入时读取 `DIR/.rcc/rules.json`，不会自动扫描当前目录或其他父目录。`DIR` 为受信任项目目录；项目规则中的 `Allow` 可在已授权能力内跳过 `Edit`/`Write`/`Shell`/`Mcp` 的六位确认（仍保留预览），因此不要把不可信目录传给 `--trust-rules`。
- 在 `chat` 中：
  - 启动时执行 `Rules::load_project(DIR)` 校验并写入本会话 options；
  - `/clear`、成功 `/model` 切换、`/resume` 会通过 `Scope::default()` 撤销 `--trust-rules` 及其它文件授权；
  - `--resume` 不能与 `--trust-rules` 同用（非空 options 拒绝，在加载会话前返回用法错误）；
  - 每条问题重建注册表时重新读取两个来源的规则文件。
- 子代理 `readonly_child()` 继承合并后策略中的 `Read`/`Glob`/`Grep` 目标规则；`Glob`/`Grep` 仍按实际候选文件路径过滤（`0.2.9` 语义）。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/permissions.rs` | `Rules::load_project` 安全路径校验与加载；`read_limited` 复用有界读取；`registry` 解析 `--trust-rules` 并合并 `target_rules` | `Rules`(164)、`Rules::load`(184)、`Rules::load_project`(197)、`read_limited`(279)、`--trust-rules`(364)、合并(432) |
| `src/repl.rs` | `chat --trust-rules DIR` 启动校验并存入会话 options | 126 |
| `src/main.rs` | USAGE 与帮助文案补充 `--trust-rules DIR` | 408–415 |

## 测试与验收

- Rust 新增 2 项单测：
  - `project_rules_load_only_from_safe_trusted_layout`：缺失 `.rcc`、`.rcc` 非目录、缺失 `rules.json`、合法加载、非法 JSON、超过 16 KiB 的报错。
  - `cli_and_project_rules_merge_with_most_restrictive_decision`：CLI `Shell ask` + 项目 `Shell allow` 仍为 `Ask`；项目 `Read deny secret.txt` 生效。
- Python `tests/rules.py` 新增 2 项：
  - `test_project_rules_merge_with_cli_rules`：项目 `Shell allow echo project*` 跳过确认并执行，同时 CLI `Shell deny echo blocked*` 拦截不执行（端到端脚本模型）。
  - `test_trust_rules_missing_layout_rejected_before_network`：缺失 `.rcc/rules.json` 时 CLI 退出码 2 且无网络请求；`chat --resume` 与 `--trust-rules` 冲突退出码 2。
- 全量：Rust **82**（71 单测 + 11 离线集成）+ Python **180** = **262** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 180 项 Python）。
- LLVM 行覆盖 **6111/6661 = 91.74%**（门限 85%）。
- Release `rcc 0.2.10`，10,250,240 字节（9.78 MB）。

## 已知边界（PERM-03 剩余）

- 仍无用户级规则文件（如 `~/.rcc/rules.json`）、隐式项目自动发现或多来源优先级/合并审计；`DIR` 只由 `--trust-rules` 显式指明。
- 不持久化信任（下次启动需再次传 `--trust-rules`）；无 `allow-always` 交互记忆或规则命中审计日志。
- `Read` 路径规则不会自动扩大为 `Glob`/`Grep` 过滤；`Shell` 规则仍匹配原始命令文本，不解析 shell 语法；`Mcp` 规则匹配完整工具名，`0.3.58` 起可带 `arguments` 按参数约束（见 [99](99-mcp-argument-rules.md)）。
- 两个来源各自最多 64 条，合并后最多 128 条；不做跨文件规则去重。
- 规则文件每条问题重新读取，无变更监听或热重载提示。
