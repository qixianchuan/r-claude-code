# 68 · Read deny 自动过滤 Glob/Grep（PERM-03 第六批）

日期：2026-12-31 · 版本：`0.3.25` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **PERM-03** 剩余项“`Read` 路径 deny 不会自动扩大为 Glob/Grep 过滤”。当前 `Policy::path_allowed(kind, path)` 只检查与搜索工具同 `kind` 的规则；用户只写 `Read` deny `secret/**` 时，`Glob`/`Grep` 仍能列出并搜索 secret 下的文件，形成读权限绕过。本批让 `Read` 的 `Deny` 规则同时作用于 `Glob`/`Grep` 候选路径过滤。

## 改前评审

### 范围

- `src/permissions.rs` `Policy::path_allowed(kind, path)`：
  - 对 `kind ∈ {Glob, Grep}` 额外检查所有 `rule.kind == Read && rule.decision == Deny` 的规则：命中 `path` 即返回 `false`（隐藏）。
  - 仅传播 `Read` 的 `Deny`；`Read` 的 `Allow` 不加入 Glob/Grep 白名单（不改变搜索工具自身的 Allow 白名单语义，避免用 `Read` allow 误缩窄搜索范围）。
  - 既有 `Glob`/`Grep` 自己的 Deny/Allow 过滤逻辑不变；`Ask` 继续忽略；`path_allowed` 只使用 `target_rules`（CLI/项目/用户规则合并后的 `Policy`）。
- `tests/rules.py`：新增 `test_read_deny_rule_filters_glob_grep_candidates`——创建 `ok.txt`、`other.txt`、`secret/a.txt`，规则仅 `Read deny secret/**` 与 `Read allow ok.txt`，运行 `Glob **/*` 与 `Grep needle`：secret 下文件被隐藏，`ok.txt`/`other.txt` 仍可见（证明 Read Deny 传播、Read Allow 不充当搜索白名单）。
- `Cargo.toml` / `Cargo.lock`：`0.3.24` → `0.3.25`。
- 文档：新增设计/复核，同步 README、README.en、`docs/30-permission-path-filter.md`、OPEN-ITEMS、路线图、验收、源码导读与 review 索引。

### 决策

1. **Deny 优先且只传播 Deny**：`Read` deny 表示该路径不应被模型读取，Glob 列名/Grep 匹配同样属于泄露；`Read` allow 只是允许读，不代表搜索只能返回该文件，故不参与 `has_allow`。
2. **不看 CLI 硬下限与 decision 冲突**：`target_rules` 合并后 Deny 永远最高优先级；本逻辑只看规则列表里的 Read Deny，与 `path_allowed` 现有过滤时机一致（搜索前逐候选路径）。
3. **保持单一路径口径**：`paths` 传入的是相对 root 的实际候选文件路径，与 Glob/Grep 规则同一 `globset` 匹配口径；不新增参数/规则语法。

### 风险

1. **行为收紧**：既有只配置 `Read deny` 的用户，其 `Glob`/`Grep` 输出会减少（预期安全修复）；依赖搜索列出被 Read deny 文件的外部脚本需改用规则例外或移除该 deny。
2. **只传播 Read Deny**：`Edit`/`Write` deny 不自动过滤搜索；跨工具语义保持最小变化，必要时后续单独设计。
3. **不覆盖 Shell**：`Shell` 不解析文件访问；`Read` deny 不会阻止 Shell 读取文件（SH-01 边界）。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；新增 Python 用例；Rust 119 + Python 220 = **339**（以实际为准）。
- `coverage.py`、Release 体积与版本 `0.3.25` 实际回填；feat + docs 两个英文提交并 push（按纪律先 Gitee 后 GitHub）。

## 改后复核

日期：2026-12-31 · 基线 `63c0818e`（`0.3.24` + 英文 README/许可整理）。

### 逐项核对

| 项 | 结果 |
|---|---|
| `path_allowed` 变更范围 | 仅在 `kind ∈ {Glob, Grep}` 时额外遍历 `target_rules`，命中 `Read && Deny` 直接返回 `false`；循环内原有本工具 Deny/Allow 白名单逻辑未改 |
| 仅传播 Deny | `Read` 的 `Allow` 不参与 `has_allow`/`allow_match`；测试中 `Read allow ok.txt` 未把 Glob/Grep 缩成只含 `ok.txt`，`other.txt` 仍在结果中 |
| 规则来源 | `target_rules` 为 user→cli→project 合并后的列表，任一来源的 Read Deny 都会生效；`Ask` 仍被忽略；CLI 硬下限不参与路径过滤 |
| 搜索/读取边界 | 只影响 `Glob`/`Grep` 候选路径过滤；`Read` 本身决策、`Shell` 行为、`Edit`/`Write` 规则语义均未改 |
| 测试覆盖 | 新增 `test_read_deny_rule_filters_glob_grep_candidates` 覆盖 Glob/Grep 不出现 `secret`、`ok.txt`/`other.txt` 均出现；既有 13 项 rules 测试与全部 Python 220 项回归通过。Rust 119 + Python 219→220 = **339**（Debug/Release 各 `Ran 220 tests ... OK`） |
| 格式与编译 | `cargo fmt` 已执行；`verify.py` 含 `cargo fmt --check`、clippy `-D warnings`、Debug/Release 全量通过；无新依赖 |
| 覆盖率 | LLVM 行覆盖 **8424/9102 = 92.55%**（`0.3.24` 8418/9095 = 92.56%；+6 行覆盖、+1 行未覆盖；门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.25`；`rcc.exe` **10,777,088 字节（10.28 MB）**（`0.3.24` 10,714,112，+62,976 / +0.59%） |
| 文档同步 | 新增 `docs/66-read-deny-filter-search.md`；同步 `docs/30-permission-path-filter.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md`、`README.en.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：行为收紧（只配 Read deny 的用户 Glob/Grep 输出减少）；`Edit`/`Write` deny 不传播；`Shell` 不受 `Read` deny 约束。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 220 tests ... OK`（Debug 与 Release 两轮）；Python inventory `rules: 13`。
- `coverage.py`：`Coverage gate passed: 8424/9102 lines; required 85.0%`；`TOTAL ... 9102 678 92.55%`。
- `rcc.exe --version`：`rcc 0.3.25`；`Length 10777088`。
