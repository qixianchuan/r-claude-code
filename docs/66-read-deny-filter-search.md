# 66 · Read deny 自动过滤 Glob/Grep（PERM-03 第六批）

日期：2026-12-31 · 版本：`0.3.25` · 平台：Windows x86_64 MSVC

`--rules` 的 `Read` deny 只作用于 `Read` 调用本身；`Glob`/`Grep` 的路径过滤只检查 `Glob`/`Grep` 规则。用户若只写 `Read deny secret/**`，搜索工具仍能列出文件名并匹配内容，形成读取限制绕过。本批让 `Read` 的 `Deny` 规则同时过滤 `Glob`/`Grep` 的实际候选路径。

## 行为

`Policy::path_allowed(kind, path)`（`src/permissions.rs`）：

- 当 `kind` 为 `Glob` 或 `Grep` 时，先检查所有 `rule.kind == Read && rule.decision == Deny` 的规则；若任一命中候选 `path`，直接返回 `false`（隐藏文件，不参与 Glob 结果/Grep 匹配）。
- 仅传播 `Read` 的 **Deny**；`Read` 的 `Allow` 不加入搜索工具白名单（搜索工具自己的 `Allow` 规则仍按原逻辑充当白名单；`Read` allow 不会缩窄 Glob/Grep 结果）。
- `Glob`/`Grep` 自身规则的 Deny/Allow 合并、`Ask` 忽略、`Read` 调用级规则裁决均不变；匹配仍使用与路径规则相同的 globset 口径（候选中立相对路径）。
- 规则来源（CLI/项目/用户）合并进同一 `Policy.target_rules`，因此任一来源的 `Read` deny 都生效；CLI 硬下限不参与路径过滤。

示例：

```json
{"rules":[{"tool":"Read","match":"secret/**","decision":"deny"}]}
```

配置后 `Glob **/*` 不再列出 `secret/` 下文件，`Grep needle` 不再返回其中匹配行；`secret` 之外的文件不受影响。

## 边界

- 只传播 `Read` Deny，不传播 `Edit`/`Write` Deny；跨工具扩大范围留待后续按需设计。
- 只影响 `Glob`/`Grep` 的逐文件过滤；`Shell` 不解析文件访问，不会被 `Read` deny 阻止（SH-01 边界）。
- 行为收紧：只配置 `Read deny` 的既有用户，其 Glob/Grep 输出会减少；依赖搜索列出被拒绝文件的外部脚本需调整规则。

## 测试与实测

- `tests/rules.py::test_read_deny_rule_filters_glob_grep_candidates`：创建 `ok.txt` / `other.txt` / `secret/a.txt`，规则仅 `Read deny secret/**` 与 `Read allow ok.txt`；`Glob **/*` 与 `Grep needle` 结果不含 `secret`，但 `ok.txt` 与 `other.txt` 均出现（证明 Deny 生效且 Read Allow 不充当搜索白名单）。
- 全量 `python scripts/verify.py`（Debug/Release）：Rust **119（108 单测 + 11 离线集成）+ Python 220 = 339** 通过（inventory `rules: 13`）。
- `python scripts/coverage.py`：LLVM 行覆盖 **8424/9102 = 92.55%**（门槛 85% 通过）。
- Release `rcc.exe` **10,777,088 字节（10.28 MB）**，`rcc --version` = `0.3.25`。
- 真实模型未重跑（Moonshot 余额 0，Anthropic `R2` 返回 HTTP 429；最近真实通过仍为 `0.3.2` 8/8）。
