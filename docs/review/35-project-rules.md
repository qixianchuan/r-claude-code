# 35 · 项目权限规则文件复核（PERM-03）

日期：2026-12-30 · 版本：`0.2.10` · 基线：`a5b37e7`（`0.2.9`） · 平台：Windows x86_64 MSVC

对应需求：[31 · 项目权限规则文件](../31-project-rules.md)、[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：为规则文件增加项目来源 `--trust-rules DIR`，读取 `DIR/.rcc/rules.json`；与 CLI `--rules FILE` 合并后沿用同一 `Deny > Ask > Allow` 与 CLI 授权硬下限。新增版本 `0.2.10`。
- **风险 1：项目内容自动提权**：若自动扫描 `.rcc/rules.json`，仓库替换规则文件即可自动批准命令。决策：必须显式 `--trust-rules DIR`；不自动发现、不读环境变量、不默认信任当前目录；`chat` 中与文件授权同生命周期，`/clear`、成功切模型、`/resume` 清空。
- **风险 2：符号链接/重解析点绕过**：`DIR/.rcc` 或 `rules.json` 若为链接可能指向受信任目录之外。决策：复用 `files::linked` 与 `symlink_metadata`，要求 `.rcc` 为真实目录、`rules.json` 为真实普通文件；大小在 metadata 与有界读取两处检查（`take(MAX_RULES_BYTES + 1)`）。
- **风险 3：合并时项目 allow 覆盖 CLI ask/deny**：若按“后者覆盖”会导致项目规则放宽 CLI 约束。决策：同一目标规则列表合并，`Deny > Ask > Allow` 固定最严格优先；CLI `ask` 与项目 `allow` 同时命中仍为 `Ask`（单测验证）。
- **风险 4：错误配置进入网络**：`--trust-rules` 缺失/非法规则应在任何模型请求前失败。决策：CLI 在 `permissions::registry` 构建时加载并返回错误（main 退出码 2）；`chat` 在 `repl::start` 参数解析时调用 `Rules::load_project` 预校验，并保留 options 供后续问题重建注册表。
- **风险 5：与 `--resume` 混用**：`chat --resume` 要求 options 为空；`--trust-rules` 与 `--rules` 一样进入 options，自然被现有检查拒绝。Python 测试覆盖。
- **风险 6：重复参数**：`--trust-rules` 出现第二次时 guard 失败落入 `USAGE`；与 `--rules` 一致。

## 改后复核

- `Rules::load_project`（`src/permissions.rs:197`）：按 `.rcc` 目录 → `rules.json` 文件顺序做 `symlink_metadata` + `files::linked` + 类型检查；metadata 长度 ≤16 KiB 后再用 `read_limited` 读取并二次检查长度；解析复用 `Rules::parse`（同一严格 JSON、1..64 条、token/pattern 校验）。错误文案区分缺失、非法 `.rcc` 目录、非法 `.rcc/rules.json`、超 16 KiB 与非法规则文件。
- `registry`（`src/permissions.rs:342-436`）：`--trust-rules` 仅接受一次，存入 `rules_dir`；在 CLI `--rules` 加载后调用 `Rules::load_project` 并把项目 `target_rules` 追加进同一 `Rules`；随后统一挂到 `Policy::with_target_rules`。CLI 硬下限与 `path_allowed` 过滤不区分来源，适用于合并结果。
- `repl.rs:126-130`：与 `--trust-hooks` 同模式，参数解析阶段调用 `Rules::load_project` 做启动校验，再写入 options；`Scope::default()` 的重置路径无需额外修改即可撤销信任。
- **子代理继承**：`readonly_child()` 通过 `Policy::target_rules_for(&[Read, Glob, Grep])` 复制合并后的只读目标规则；项目 `Read deny` 对子代理同样生效。
- **测试**：Rust 新增 2 项（`project_rules_load_only_from_safe_trusted_layout`、`cli_and_project_rules_merge_with_most_restrictive_decision`）；Python 新增 2 项（项目 allow + CLI deny 端到端、缺失布局/`--resume` 冲突联网前拒绝）。全量 Rust 82（71 单测 + 11 离线集成）+ Python 180 = **262**；`scripts/verify.py` 通过；LLVM 行覆盖 6111/6661 = **91.74%**；Release `rcc 0.2.10` 10,250,240 字节（9.78 MB）。

## 非阻塞观察

1. 项目规则文件每个问题重建注册表时重新读取；启动校验与实际使用之间若文件被替换，会按读取时内容生效，未做 TOCTOU 防护；与 `--rules` 行为一致，`--trust-rules` 只应指向受信任且稳定的目录。
2. 合并上限为两文件各 64 条，共最多 128 条；无跨来源去重或冲突诊断输出（最终结果按固定优先级收敛）。
3. `--trust-rules` 不要求 `DIR` 等于 `--root`；它只定义规则来源目录，不授予文件范围。建议用户传同一项目目录，文档已说明。
4. 用户级规则文件、隐式发现、`allow-always` 与审计日志仍在 PERM-03 剩余边界。

## 结论

**通过，可提交。** PERM-03 的显式项目规则目录来源关闭；剩余用户级规则、隐式发现、`allow-always` 与审计继续挂 PERM-03。
