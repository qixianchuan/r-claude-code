# 37 · 用户级权限规则文件复核（PERM-03 续）

日期：2026-12-30 · 版本：`0.2.12` · 基线：`943d4f7`（`0.2.11`） · 平台：Windows x86_64 MSVC

对应需求：[33 · 用户级权限规则文件](../33-user-rules.md)、[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)。

## 改前评审

- **范围**：新增用户级规则文件自动发现 `~/.rcc/rules.json`（Windows `%LOCALAPPDATA%\.rcc\rules.json`），与 CLI `--rules`、项目 `--trust-rules` 合并。版本 `0.2.12`。
- **风险 1：用户目录缺失/无文件导致失败**：很多环境没有 `.rcc` 或 rules.json；必须将 `NotFound` 视为“无用户规则”而不是错误。决策：`load_user_from` 对 `.rcc` 和 `rules.json` 的 `symlink_metadata` 分别匹配 `NotFound` 返回空规则；环境变量缺失/非绝对路径也返回空规则。
- **风险 2：`.rcc` 自身在测试/环境中被创建为目录**：`tests/session.py` 等会创建 `home/.rcc/sessions`，用户目录通常有 `.rcc` 目录但无 `rules.json`；已覆盖回归（全部 Python 182 项通过）。
- **风险 3：链接/重解析点或非法内容绕过**：用户状态目录若被链接或放置非普通文件应拒绝；复用 `files::linked` 与 `symlink_metadata`，`.rcc` 要求真实目录、`rules.json` 要求真实普通文件；大小/JSON/条数/`ask` 限制复用 `Rules::parse`。错误必须在联网前暴露：CLI 退出码 2；`chat` 在 `repl::start` 参数解析后调用 `Rules::load_user()?` 预校验。
- **风险 4：来源合并放宽限制**：用户 allow 与 CLI ask/deny 冲突时不能放宽；统一合入同一 `target_rules`，保持 Deny > Ask > Allow；CLI 基础 `decide(kind)` 仍为硬下限。
- **风险 5：测试环境串扰**：单元测试不能依赖真实用户目录；提供可测 seam `Rules::load_user_from(home)` 直接对临时目录测试；Python 集成测试使用隔离的 `LOCALAPPDATA`/`HOME` 临时 home 写入 `.rcc/rules.json`。
- **风险 6：`--resume` 语义**：用户级规则自动加载不进入 `options`，不影响 `chat --resume`；`--resume` 本来就没有文件权限，规则无实际工具可作用。`repl::start` 仍预校验用户规则以尽早报告损坏配置。

## 改后复核

- `Rules::load_user`（`src/permissions.rs:222`）通过 `user_state_home`（`:321`）取 `LOCALAPPDATA`（Windows）/`HOME`（Unix），仅接受绝对路径；`Rules::load_user_from`（`:229`）先查 `<home>/.rcc`：`NotFound` → 空规则、链接或非目录 → `Invalid user rules directory`；再查 `.rcc/rules.json`：`NotFound` → 空规则、链接或非普通文件 → `Invalid user rules file`；大小 >16 KiB → `User rules file exceeds 16 KiB`；读取用 `read_limited` 二次限长；解析复用 `Rules::parse`。
- `registry`（`src/permissions.rs:479`）：先 `Rules::load_user()?`，再追加 CLI `--rules` 与项目 `--trust-rules` 的 `target_rules`；合并结果统一挂到 `Policy::with_target_rules`，`decide_call`/`path_allowed`/`readonly_child` 无需区分来源。
- `repl.rs:146`：参数解析后、`--resume` 候选加载前调用 `Rules::load_user()?`，损坏用户规则立即返回静态错误并由 `main` 转为退出码 2；正常无文件返回空规则不产生副作用。
- **测试**：Rust 新增 `user_rules_load_from_state_home` 覆盖缺失/空目录/合法/非法/超限/非目录；Python 新增 `test_user_rules_auto_load_and_invalid_fails_before_network` 走真实二进制、隔离 HOME、验证自动加载 deny 与错误配置联网前拒绝。全量 Rust 85（74 单测 + 11 离线集成）+ Python 182 = **267**；`scripts/verify.py` 通过；LLVM 行覆盖 6295/6851 = **91.88%**；Release `rcc 0.2.12` 10,308,096 字节（9.83 MB）。

## 非阻塞观察

1. 用户级规则自动加载后，真实用户若在 `%LOCALAPPDATA%\.rcc\rules.json` 放置规则，会影响所有项目；这是有意的用户策略，但无单次禁用开关（可临时移走文件）。未实现 `RCC_NO_USER_RULES` 之类逃逸开关，避免增加隐藏状态。
2. 单元测试通过 `Rules::load_user_from` 隔离目录；但 `permissions::registry` 在生产路径调用 `load_user()` 仍读取进程环境。当前测试机器真实用户目录不存在 `rules.json`，如未来存在可能影响未设置隔离环境的 Rust 单测；CI/发布测试建议统一隔离环境。
3. 用户规则文件同样每条问题重新读取；未做文件变更监控或解析缓存，开销与 `--rules` 同量级（≤64 条）。
4. 仍无 `allow-always` 交互记忆、审计日志、来源标签或项目自动发现，保留在 PERM-03。

## 结论

**通过，可提交。** 用户级规则自动加载落地，PERM-03 剩余边界收窄为隐式项目发现、`allow-always` 与审计等。
