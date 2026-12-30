# 34 · 权限规则按实际文件过滤搜索复核（PERM-02）

日期：2026-12-30 · 版本：`0.2.9` · 基线：`faf3a11`（`0.2.8`） · 平台：Windows x86_64 MSVC

对应需求：[30 · 权限规则按实际文件过滤搜索](../30-permission-path-filter.md)、[29 · 权限规则文件 v0](../29-permission-rules.md)。

## 改前评审

- **问题**：v0 中 `Glob`/`Grep` 规则匹配模型的 `pattern` 参数。对 `Read` 配置的路径 `deny` 无法阻止 `Grep` 搜索到同一文件；即使为 `Grep` 配置 `secret/** deny`，只匹配 pattern 本身也无法覆盖 `Grep --pattern needle` 这类调用，敏感文件仍可能进入模型上下文。
- **方案**：`Glob`/`Grep` 的 `decide_call` 只返回基础能力决策；在 `Registry::invoke` 搜索前用 `Policy::path_allowed(kind, path)` 逐候选文件过滤：Deny 命中隐藏；存在任意 Allow 规则时只保留 Allow 命中（白名单）；只有 Deny 规则时保留其它文件。搜索层新增带 `include` 谓词的 `cancellable_filtered`，旧 `cancellable` 保持默认全包含。
- **风险**：过滤后计数/截断必须只统计可见文件；取消检查必须在过滤分支前也执行；`readonly_child` 必须继承目标规则；`Glob` 通配符 `secret/**` 不应因改为路径过滤而误把 pattern 当路径裁决。上述均写入测试：`search_rules_filter_actual_paths_and_allow_lists`、`search_path_rules_filter_glob_and_grep_results`、`test_glob_grep_rules_filter_actual_files`。
- **兼容性**：`0.2.8` 尚未给 `Glob`/`Grep` 写过规则的用户不受影响（无规则时行为不变）；已有 `Glob`/`Grep` 规则语义发生明确变化，在 [30](../30-permission-path-filter.md) 与 [29](../29-permission-rules.md) 顶部说明。

## 改后复核

- `Policy::decide_call`（`src/permissions.rs:101`）：`base == Deny` 先返回；`Glob`/`Grep` 直接返回 `base`，不进入参数目标规则匹配；`Read`/`Edit`/`Write`/`Shell`/`Subagent`/`Mcp` 行为保持不变。
- `Policy::path_allowed`（`src/permissions.rs:127`）：`Ask` 规则被忽略（加载时已拒绝只读工具 `ask`）；Deny 命中立即 false；记录是否存在 Allow 规则与 Allow 命中；最终 `!has_allow || allow_match`。单测覆盖只有 Deny、Allow 白名单 + Deny 例外、无规则和 `Read` 类型不被搜索路径过滤影响。
- `search::cancellable_filtered`（`src/search.rs:22`）：Glob 在每个候选路径前检查 `stop` 并仅在 `include(name)` 为真时匹配；Grep 在进入每个文件前检查 `stop`、跳过被排除文件，保留每 64 行取消检查。`cancellable` 委托 `cancellable_filtered(..., &|_| true)`，现有 `cancelled_search_does_not_return_partial_results` 与 CLI 搜索调用不受影响。
- `Registry::invoke`（`src/tools.rs:271-277`）：`Glob`/`Grep` 分别用 `Kind::Glob`/`Kind::Grep` 闭包调用 `path_allowed`；过滤发生在 `search` 计数与 200/100 行截断之前，被隐藏文件不会贡献匹配数或截断提示。
- 子代理：`readonly_child` 已把 `Read`/`Glob`/`Grep` 目标规则复制到子策略；子代理 `invoke` 同样走 `search::cancellable_filtered`，无需额外改动。
- **测试**：Rust 69 单测 + 11 离线集成 = 80；Python 178（`tests/rules.py` 5 项，新增端到端 Glob/Grep 过滤）。`scripts/verify.py` 通过；LLVM 行覆盖 5993/6539 = 91.65%；Release `rcc 0.2.9` 10,250,752 字节（9.78 MB）。

## 非阻塞观察

1. `Read` 的路由仍按调用 `file_path` 拒绝，不会自动写入 `Glob`/`Grep` 的路径过滤；需要在规则文件按工具分别声明，文档已明确示例与边界。
2. `Glob` 的 `allow` 规则作为白名单后，若无任何 Allow 规则则所有未 Deny 路径可见；这与常见 allow-list 语义一致，但用户需注意“加一条 allow 会收窄该工具全部可见范围”，已写入 [30](../30-permission-path-filter.md)。
3. 过滤不改变 `Glob`/`Grep` 的 pattern 校验、结果条数上限或取消语义；纯路径过滤不引入新依赖。
4. 若后续希望“`Read` deny 自动作用于所有文件读取工具”，可作为 PERM-03 的统一路径策略设计，不在本批隐式改变工具规则作用域。

## 结论

**通过，可提交。** PERM-02 的 Glob/Grep 实际文件路径过滤子项关闭；剩余边界转记 PERM-03（规则来源/信任优先级、`allow-always`、审计与持久化、shell 语法解析等）。
