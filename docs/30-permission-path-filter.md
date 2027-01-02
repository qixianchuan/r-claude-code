# 30 · 权限规则按实际文件过滤搜索（PERM-02 收口）

日期：2026-12-30 · 版本：`0.2.9` · 平台：Windows x86_64 MSVC（实测）

> 后续变更：`0.3.55` 起同一用户问题内支持按精确调用的 `allow-always` 审批记忆（[96](96-allow-always-approval.md)）；`0.3.60` 起 `Read` 规则支持 `ask`（[101](101-read-ask-rules.md)），`Glob`/`Grep` 的 `ask` 仍被拒绝；本文保留 `0.2.9` 快照。

对应 [29 · 权限规则文件 v0](29-permission-rules.md) 的后续：修复 v0 中 `Glob` / `Grep` 规则只匹配 `pattern` 参数、`Read` 路径 `deny` 无法阻止搜索命中敏感文件的问题。`0.2.9` 起，`Glob` / `Grep` 的目标规则改为在搜索时**按实际候选文件路径逐文件过滤**。

> 后续变更（`0.3.25`）：`Read` 的 `Deny` 规则现在也会过滤 `Glob`/`Grep` 候选路径（仅传播 Deny，`Read` Allow 不充当搜索白名单），见 [66 · Read deny 自动过滤 Glob/Grep](66-read-deny-filter-search.md)。

## 变更语义

- `Read` / `Edit` / `Write`：仍然匹配调用参数 `file_path`；`Shell` 匹配原始 `command` 文本；`Subagent` 匹配 `prompt`；`Mcp` 匹配完整工具名 `mcp__server__tool`（与 `0.2.8` 一致）。
- `Glob` / `Grep`：
  - `Policy::decide_call` 不再用规则匹配 `pattern` 参数，只保留 CLI 能力下限：基础 `Deny`（未授权搜索工具）仍直接拒绝；基础 `Allow` 进入搜索。
  - 对每个候选文件路径调用 `Policy::path_allowed(kind, path)`：
    0. `0.3.25` 起：`Glob`/`Grep` 先检查所有 `Read` 的 `Deny` 规则，命中即隐藏（仅 Deny 传播，Read Allow 不参与白名单）；
    1. 任一该工具的 `deny` 规则命中路径 → 隐藏该文件；
    2. 否则若该工具存在任意 `allow` 规则 → **只保留命中至少一条 allow 的路径**（allow 充当白名单）；
    3. 否则（只有 deny 规则或没有规则）→ 保留未被拒绝的路径。
  - 先过滤再执行 glob 匹配或逐行正则匹配；被过滤的文件不会出现在 `Glob` 列表、`Grep` 命中行或计数中。全部被过滤时返回 `No matches`。
  - 只读子代理 `readonly_child()` 仍继承父策略的 `Read`/`Glob`/`Grep` 目标规则，因此子代理搜索同样受限。
- `target_rules_tune_only_enabled_tools_and_keep_precedence` 的基础能力测试保持有效；`Glob`/`Grep` 的 `ask` 仍在规则加载时被拒绝（搜索工具不提供审批 UI；`Read` 自 `0.3.60` 起支持 `ask`，见 [101](101-read-ask-rules.md)）。

示例：

```json
{
  "rules": [
    {"tool": "Glob", "match": "src/**", "decision": "allow"},
    {"tool": "Glob", "match": "src/generated/**", "decision": "deny"},
    {"tool": "Grep", "match": "secrets/**", "decision": "deny"},
    {"tool": "Read", "match": "secrets/**", "decision": "deny"}
  ]
}
```

- `Glob` 只列出 `src/**` 下且不在 `src/generated/**` 的路径；
- `Grep` 仍搜索所有文件，但跳过 `secrets/**` 下文件；
- `Read secrets/x` 直接返回 `Tool denied`；`0.3.25` 起 `Read` 的 `Deny` 规则也会自动过滤 `Glob`/`Grep` 候选路径（上例中 `Grep` 无需再单独写同模式规则；`Read` 的 `Allow` 不会影响搜索白名单）。

## 实现位置

| 文件 | 内容 | 入口 |
|---|---|---|
| `src/permissions.rs` | `Glob/Grep` 的 `decide_call` 只回基础决策；新增 `path_allowed` 逐路径 deny/allow-list | `decide_call`(101)、`path_allowed`(127) |
| `src/search.rs` | 新增可传入 `include` 过滤器的搜索；保留旧 `cancellable` 包装；逐文件检查取消 | `cancellable`(14)、`cancellable_filtered`(22) |
| `src/tools.rs` | `Glob/Grep` 调用搜索时传入 `policy.path_allowed` 闭包 | 271–277 |

取消语义保持：`Glob` 每个候选路径前检查 `stop`，`Grep` 每个文件进入及每 64 行检查 `stop`；取消返回 `Cancelled`，不会返回部分结果。

## 测试与验收

- Rust 新增 2 项单测：`search_rules_filter_actual_paths_and_allow_lists`（路径过滤/allow-list/只读不受影响）与 `search_path_rules_filter_glob_and_grep_results`（真实临时目录中 Glob 与 Grep 均隐藏 `secret/**`、保留 `ok.txt`）。
- Python `tests/rules.py` 新增 1 项 `test_glob_grep_rules_filter_actual_files`（端到端脚本模型调用 Glob/Grep，断言结果中无 `secret`、有 `ok.txt`）。
- 全量：Rust **80**（69 单测 + 11 离线集成）+ Python **178** = **258** 项测试；`python scripts/verify.py` 通过（Debug/Release 各 178 项 Python）。
- LLVM 行覆盖 **5993/6539 = 91.65%**（门限 85%）。
- Release `rcc 0.2.9`，10,250,752 字节（9.78 MB）。

## 已知边界（转 PERM-03）

- `Read` 路径规则仍只作用于 `Read` 调用；不会自动把同一路径加入 `Glob`/`Grep` 过滤，需要按工具分别配置。
- 规则只匹配最终候选文件路径字符串；不解析符号链接目标（快照本身拒绝链接/重解析点）、不做大小写归一化或路径别名归一化。
- Shell 规则仍匹配原始命令文本，不解析 shell 语法；`Mcp` 规则匹配完整工具名，`0.3.58` 起可带 `arguments` 按参数约束（见 [99](99-mcp-argument-rules.md)）。
- 仍无项目/用户规则自动发现、来源优先级、`allow-always`、审计日志或跨会话持久化；规则文件每条问题重新加载。
- `Glob`/`Grep` 的 `allow` 白名单与 `deny` 合并按固定 `deny > allow-list` 规则，不支持按路径分组的规则优先级或例外嵌套。
