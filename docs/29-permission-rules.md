# 29 · 权限规则文件 v0（PERM-01 / PERM-02）

日期：2026-12-30 · 版本：`0.2.8` · 平台：Windows x86_64 MSVC（实测）

> 后续变更：`0.2.9` 把 `Glob`/`Grep` 规则从“匹配 pattern 参数”改为“搜索时按实际候选文件路径过滤”，见 [30 · 权限规则按实际文件过滤搜索](30-permission-path-filter.md)；`0.3.47` 起 `Subagent` 规则支持 `ask`（命中时启动前预览 prompt 并六位确认，默认 `--allow-subagent` 仍不询问），`Read`/`Glob`/`Grep`/`Skill` 当时仍拒绝 `ask`（见 [88 · Subagent 规则的 ask 审批](88-subagent-ask-rules.md)）；`0.3.55` 起同一用户问题内支持按精确调用的 `allow-always` 审批记忆（`approval:"remembered"`，不跨问题、不写规则，见 [96](96-allow-always-approval.md)）；`0.3.58` 起 `Mcp` 规则可带可选 `arguments`（参数名 → glob，仅 `Mcp`，1..8 个，标量文本匹配），只有工具名与全部参数约束同时命中才算规则命中，审计仍不记参数（见 [99 · Mcp 规则按参数约束](99-mcp-argument-rules.md)）；`0.3.60` 起 `Read` 规则也支持 `ask`（命中时读取前打印 `READ <path>` 并六位确认，`!` 记忆同样适用；`Glob`/`Grep`/`Skill` 仍拒绝，见 [101 · Read 规则的 ask 审批](101-read-ask-rules.md)）；本文保留 `0.2.8` 当时的实现与边界快照，其余工具语义不变。

对应[权限判定内核（L2）](23-permission-kernel.md)的后续：在原有 CLI flag → `Allow / Ask / Deny` 内核之上，新增**显式规则文件** `--rules FILE`，按工具参数做 glob 匹配，支持目标级 `deny` 与 `allow`，并保留“CLI 授权是硬下限、Deny 永远优先”的安全边界。

## 用法与格式

```powershell
.\target\release\rcc.exe -p "检查状态" --root . --allow-shell --rules .\rules.json
.\target\release\rcc.exe -p "整理项目" --root . --share-project --rules .\rules.json
.\target\release\rcc.exe chat --root . --allow-edit notes.txt --rules .\rules.json
```

规则文件是显式传入的可信 JSON，严格校验（未知字段拒绝）：

- 文件必须是普通文件，**≤16 KiB**；规则 **1..64 条**；`match` 非空、**≤512 字节**、无 NUL；glob 必须可编译。
- 顶层只允许 `rules` 数组；每条规则只允许 `tool`、`match`、`decision` 三个字段。
- `tool`：`Read` / `Glob` / `Grep` / `Edit` / `Write` / `Shell` / `Subagent` / `Mcp`（大小写敏感）。
- `decision`：`allow` / `ask` / `deny`；`ask` 仅允许用于 `Edit` / `Write` / `Shell` / `Mcp` 这些本来就有六位确认的工具，其余工具写 `ask` 会在加载时报错。

```json
{
  "rules": [
    {"tool": "Read", "match": "secrets/**", "decision": "deny"},
    {"tool": "Shell", "match": "git status*", "decision": "allow"},
    {"tool": "Shell", "match": "rm -rf*", "decision": "deny"},
    {"tool": "Edit", "match": "notes.txt", "decision": "allow"},
    {"tool": "Mcp", "match": "mcp__demo__echo", "decision": "allow"}
  ]
}
```

## 判定语义

1. **CLI flag 是能力硬下限**：`Policy::decide(kind)` 仍由现有 `--root` / `--allow-read` / `--share-project` / `--allow-edit` / `--allow-shell` / `--allow-subagent` / `--mcp-config` 生成基础规则。基础决策为 `Deny` 的工具，规则文件**不能**把它打开。
2. **目标规则只调整已启用工具的调用**：`Policy::decide_call(call)` 在基础决策非 `Deny` 时，对所有 `tool` 与调用类型一致且 `match` 命中目标字符串的规则按 **Deny > Ask > Allow** 合并；没有任何规则命中则回落到基础决策。
3. 对基础已是 `Allow` 的只读/子代理工具（`Read`、`Glob`、`Grep`、`Subagent`）：`allow` 不改变行为，`deny` 拦截匹配调用，不支持 `ask`。
4. 对基础是 `Ask` 的修改/命令/外部工具（`Edit`、`Write`、`Shell`、`Mcp`）：
   - `deny`：`precheck` 返回 `Tool denied`，不进入审批/执行，并计入连续拒绝计数；
   - `ask`：与默认一致，继续显示预览与六位确认码；
   - `allow`：仍显示预览（`Edit`/`Write` 的 diff、`SHELL ...`、`MCP ...`），但**跳过六位数字确认**直接执行。
5. 连续 3 次拒绝后直接拒绝的 `DenialTracker` 逻辑不变；规则文件命中的 `deny` 也会进入该计数。

### 匹配目标

| 工具 | 参与匹配的字符串 | glob 模式 |
|---|---|---|
| `Read` / `Edit` / `Write` | 调用参数 `file_path` | 路径模式：`literal_separator(true)`，`*` 不跨 `/`，`**` 可跨目录 |
| `Glob` / `Grep` | 调用参数 `pattern` 本身（不是实际扫描到的文件名） | 路径模式 |
| `Shell` | 原始命令文本 `command`（未解析 shell 语法） | 文本模式：`*` 可匹配任意字符含 `/` |
| `Subagent` | `prompt` 文本 | 文本模式 |
| `Mcp` | 完整工具名 `mcp__server__tool` | 文本模式 |

## 安全与信任边界

- `--rules FILE` 是**显式信任入口**，不读取项目目录里的隐含规则文件，也不持久化；只有命令行明确传了路径才生效。规则文件应视为与命令行同等权限的受信任输入。
- Shell 的 `allow` 是**原始命令字符串 glob**，不做 shell 语法解析：`echo *` 会匹配 `echo ok && 任意命令`。请使用精确命令或很窄的前缀/模式，不要用宽泛 `*` 放行。`Edit`/`Write` 的 `allow` 同理只匹配 `file_path`，不会替代目标文件授权检查。
- `Mcp` 的 `match` 匹配完整工具名；`0.3.58` 起可再加可选 `arguments`（参数名 → glob，标量文本匹配，全部列出参数命中才算命中，见 [99](99-mcp-argument-rules.md)）按参数约束，未列出的参数忽略。不带 `arguments` 的 `allow` 等于自动批准该工具的所有参数；需要逐次审批时不要为它配置 `allow`。
- `Glob` / `Grep` 的 `match` 匹配模型给出的 pattern 参数，而不是最终命中的文件；因此对 `Read` 配置的路径 `deny` **不会过滤** `Grep` 搜索内容。写规则时请单独为 `Glob` / `Grep` 配置拒绝规则，或改用不含敏感文件的授权范围。这是 v0 的已知边界（PERM-02）。
- 子代理 `readonly_child()` 会继承父策略中 `Read` / `Glob` / `Grep` 的目标规则，避免子代理绕过父级路径拒绝；`Edit` / `Write` / `Shell` / `Mcp` 的目标规则不会带入只读子注册表。
- `chat` 中 `--rules` 与其他文件授权参数同生命周期：`/clear`、成功 `/model` 切换、`/resume` 会清空；`--resume` 不能与 `--rules` 同用；每条问题重新构建注册表时会重新读取并校验规则文件。

## 源码位置（当前行号）

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/permissions.rs` | `TargetRule`、`Policy::decide_call`、`Rules::load/parse`、`--rules` 解析与策略装配 | `TargetRule`(22)、`Policy::decide_call`(101)、`target_of`(122)、`Rules`(138)、`Rules::load`(158)、`Rules::parse`(179)、`registry`(273) |
| `src/tools.rs` | 调用级决策、按决策控制审批、子注册表继承 | `decision_call`(178)、`precheck`(181)、`modify`(281)、`prepare_shell`(304)、`readonly_child`(348)、`prepare_mcp`(375) |
| `src/edit.rs` | `Plan::apply(restore, approve)` 可选跳过确认，预览/锁/检查点不变 | `apply`(222) |
| `src/main.rs` | Shell / MCP 分支按 `decision_call != Allow` 决定是否确认 | 260、314 |
| `src/repl.rs` | `chat --rules FILE` 参数校验与持久化 | 120 |

## 测试与验收

- Rust 新增 4 项单测：`target_rules_tune_only_enabled_tools_and_keep_precedence`（硬下限、路径/文本 glob、Deny>Ask>Allow）、`rules_file_validation_and_load_bounds`（严格 JSON、字段/工具/决策校验、`ask` 限制、64 条/512 字节/16 KiB 边界）、`rules_file_wires_into_registry_and_readonly_child`（注册表接线与子代理继承、重复 `--rules` 拒绝）、`rules_allow_skips_approval_and_deny_blocks_execution`（Edit 允许跳过确认并落盘、Shell 允许执行与拒绝不执行）。
- Python 新增 5 项：`tests/rules.py` 4 项（Shell allow 跳过确认且 deny 阻止执行、Read 路径 deny、Edit 跳过确认、非法/重复 `--rules` 与 `--resume` 冲突在联网前拒绝）与 `tests/mcp_stdio.py` 1 项（Mcp allow 跳过确认、deny 不调用工具）。Python 合计 177。
- 全量：Rust 78（67 单测 + 11 离线集成）+ Python 177 = **255** 项测试；`python scripts/verify.py` 的格式、严格 Clippy、Debug/Release 各 177 项 Python 测试全部通过。
- LLVM 行覆盖 **5887/6433 = 91.51%**（门限 85%），`permissions.rs` 行覆盖 98.97%（680 行覆盖、7 行未覆盖）。
- Release `cargo build --release --offline --locked` 通过；`rcc --version` = `rcc 0.2.8`；体积 9.78 MB（10,253,312 字节）。

## 已知边界（PERM-02）

- 规则只匹配调用参数文本，不解析 shell 语法、不检查实际文件集合；`Glob`/`Grep` 的路径级拒绝需要专门设计过滤实际文件/命中行的机制。
- 不支持项目/用户规则文件自动发现、来源优先级、`allow-always` 交互记忆、审计日志或跨会话持久化（`0.3.55` 起问题内精确调用的 `allow-always` 已支持，见 [96](96-allow-always-approval.md)；项目/用户规则来源与审计见 [31](31-project-rules.md)、[33](33-user-rules.md)、[35](35-rules-audit.md)；本文保留 0.2.8 快照）。
- `ask` 只对原本需要六位确认的四个工具有效，只读工具不支持 `ask`；`allow` 不能越过 CLI 未授予的工具能力。
- 规则文件每条问题重新读取；未提供文件变更监听或热重载提示。
- `DenialTracker` 的键/生命周期不变（精确 `(Kind, target)`，内存计数，`/clear`、切模型、恢复会话与进程退出清空）。
