# 33 · 权限规则文件 v0 复核（PERM-01 / PERM-02）

日期：2026-12-30 · 版本：`0.2.8` · 基线：`47a5725`（`0.2.7`） · 平台：Windows x86_64 MSVC

对应需求：[29 · 权限规则文件 v0](../29-permission-rules.md)、[OPEN-ITEMS · PERM-02](../OPEN-ITEMS.md)。

## 改前评审：范围与风险

- **范围**：只增加显式 `--rules FILE` 规则文件（严格 JSON ≤16 KiB、1..64 条），基于已有 `globset` 做参数级 glob 匹配；不新增依赖、不改变默认无规则时的行为。目标是把 `permissions.rs` 的 Kind 级 `Policy` 扩展为 `decide_call(call)`，按 **Deny > Ask > Allow** 合并目标规则，并保持“CLI flag 是硬下限”。
- **风险 1：规则文件越权**：如果规则 `allow` 能打开 CLI 未授权的工具，会绕过既有沙箱边界。决策：`Policy::decide_call` 先取 `decide(kind)`，为 `Deny` 直接返回 `Deny`，规则不参与；规则 `allow` 只能把已启用的 `Ask` 工具（Edit/Write/Shell/Mcp）降为 `Allow`。
- **风险 2：跳过审批后副作用失控**：`Edit`/`Write` 跳过 `approval::confirm` 后仍需保留 diff 预览、提交锁、检查点、原子替换和最终校验；`Shell`/`Mcp` 仍打印预览，再用 `approve` 参数控制是否进入 `confirm`。`Plan::apply` 新增显式 `approve: bool`，只有规则明确 `allow` 时为 `false`。
- **风险 3：只有部分位置生效**：Shell 有 `main.rs` 与 `tools::batch` 两条执行路径，MCP 同样两条（Agent 主路径与 batch 守卫）；两处都必须用 `decision_call` 控制确认。`Read`/`Glob`/`Grep` 的 `invoke` 与 `modify` 也要改用 `decision_call`，否则规则 `deny` 会被基础 `Allow` 绕过。
- **风险 4：子代理绕过父级路径规则**：`readonly_child()` 原先只复制 Kind 级规则。若不复制 `Read`/`Glob`/`Grep` 的目标规则，父级 `Read deny secrets/**` 可被 `Subagent` 读绕过。决策：`Policy::target_rules_for(&[Read, Glob, Grep])` 传入子注册表，并加单测。
- **风险 5：配置面与拒绝面不一致**：只读工具没有审批 UI，若允许其规则写 `ask` 会静默失效或卡住；决策：加载时拒绝只读工具/子代理的 `ask`，仅 `Edit`/`Write`/`Shell`/`Mcp` 接受。规则文件错误必须在联网前以退出码 2 拒绝；重复 `--rules` 同样拒绝；`chat --resume` 与非空 options 冲突沿用现有校验。
- **风险 6：匹配语义误读**：`Shell` 的 glob 是原始命令文本匹配，不做 shell 解析；`Mcp` 只匹配完整工具名不匹配参数；`Glob`/`Grep` 匹配 pattern 参数而不是实际命中文件。这些作为安全边界写入 [29 号文档](../29-permission-rules.md)，不假装具备语义解析能力。

## 改后复核

逐项核对实现与测试，未发现阻塞问题：

- **硬下限**：`Policy::decide_call`（`src/permissions.rs:101`）首行取 `decide(kind)`，为 `Deny` 立即返回；新增单测 `target_rules_tune_only_enabled_tools_and_keep_precedence` 用空基础策略 + `Read allow *` 验证仍为 `Deny`。
- **优先级**：目标规则合并分支实现 Deny > Ask > Allow，与 Kind 级规则口径一致；单测覆盖 `git * allow` 与 `git push* ask` 叠加、`git push --force* deny` 覆盖、`Read ok.txt allow` 与 `secret/** deny`。
- **审批跳过路径**：`Registry::modify`（`src/tools.rs:281`）读取 `decision_call` 后把 `decision != Allow` 传给 `Plan::apply`（`src/edit.rs:222`）；`main.rs:260`（MCP）与 `main.rs:314`（Shell）、`tools.rs:304/375`（batch 两路径）都传入 `decision != Allow`。`prepare_shell`/`prepare_mcp` 在 `approve=false` 时仍先 `eprintln!` 预览，只跳过 `approval::confirm`。
- **规则文件校验**：`Rules::load`（`src/permissions.rs:158`）先查普通文件与 16 KiB 上限，再用 `take(MAX_RULES_BYTES + 1)` 限制读取，二次检查长度；`Rules::parse`（`:179`）拒绝未知字段、非 1..64 条、非法工具/决策、只读工具 `ask`、空/超长/NUL pattern 与非法 glob。重复 `--rules` 在 `registry` 的 guard 落入 `USAGE`。
- **子代理继承**：`readonly_child`（`src/tools.rs:348`）通过 `target_rules_for` 复制 `Read`/`Glob`/`Grep` 的目标规则；`rules_file_wires_into_registry_and_readonly_child` 验证父与子均对 `secret.txt` 返回 `Deny`、`ok.txt` 返回 `Allow`。
- **chat 集成**：`repl.rs:120` 在启动时用 `Rules::load` 做显式校验并保存 `--rules FILE` 到 options；`/clear`、成功 `/model` 切换、`/resume` 走 `Scope::default()` 清空；`--resume` + `--rules` 在 `repl::start` 的 `options.is_empty()` 检查被拒绝（`tests/rules.py` 覆盖，未联网）。
- **测试**：Rust 67 单测 + 11 离线集成 = 78（新增 4 项：`permissions.rs` 3 项与 `tools.rs` 1 项，详见 [29](../29-permission-rules.md)）；Python 177（新增 `tests/rules.py` 4 项、`tests/mcp_stdio.py` 1 项 Mcp allow/deny）。`scripts/verify.py` 通过，Release `rcc 0.2.8` 为 10,253,312 字节（9.78 MB）。

## 非阻塞观察

1. `Rules::load` 使用 `std::fs::metadata` 跟随符号链接；显式 `--rules` 路径本身是受信任输入，如需与 hooks 一致拒绝符号链接，可后续统一。
2. `Registry::schemas()` 按 Kind 级基础决策暴露工具，不会因某条路径规则全 `deny` 而隐藏该工具 schema；模型仍可在调用时收到 `Tool denied`，这是“规则只匹配调用参数”的直接结果，已写入边界。
3. `Glob`/`Grep` 的目标规则匹配 pattern 参数，不解析实际文件集合；真正按路径过滤搜索结果需要修改 `Files`/`search` 的候选集合，单独列为 PERM-02，不在本批伪装成已解决。
4. `chat --rules FILE` 每条问题重建注册表时重新读取规则文件；当前无变更提示或热重载通知，与配置类输入的其他行为一致。
5. `Rules` 文件不持久化、不自动发现项目配置；这是有意保持“显式信任入口”，后续如增加项目级规则需先设计信任确认与来源优先级。

## 结论

**通过，可提交。** PERM-01 的“显式规则文件 + 参数级 glob 匹配 + allow/deny”子项关闭；剩余边界升级记录为 PERM-02（实际文件集合过滤、来源优先级/信任、审计与持久化等）。
