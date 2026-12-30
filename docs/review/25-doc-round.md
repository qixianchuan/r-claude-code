# 25 · 文档轮复核：README 重构与源码导读

日期：2026-12-30 · 基线：`c49f2ca`（`0.2.0-dev.9`）

范围：重构 `README.md`（HERO、三步上手、能力一览、数字速览、`<details>` 完整文档）、新增 `assets/banner.svg` 与 `docs/19-source-guide.md`、修订 `docs/01-learning.md` 与 `docs/02-plan.md`，本轮新增 `docs/README.md`。不改 `src/` 与 `tests/`。

## 改前 Review

| # | 级别 | 位置 | 问题 | 处理 |
|---|---|---|---|---|
| 1 | 中 | `README.md` 顶部锚点 ×2 | `#-完整文档` 指向 `<summary>`；GitHub 只为 heading 生成锚点，summary 不是 heading | 正文前补 `<a name="完整文档"></a>`，链接改为 `#完整文档` |
| 2 | 中 | `README.md` 退出码表 | 退出码 3 写“截断”，但 `finish_reason: length` 走 `stream.rs:192` → `Status::OutputLimit`，属退出码 4 | 3 改为“未完成流、非法工具调用”；4 补“含 `length` 截断” |
| 3 | 低 | `README.md` 快照过滤列表 | `credentials*` 与实现不符：`files.rs:150-153` 是精确匹配 `credentials` / `credentials.json`，无通配 | 改为精确名单 |
| 4 | 低 | `README.md` 编辑限制 | “前缀匹配的长度上限在替换前复核”表述不准：`edit.rs:166-169` 是在替换前按出现次数计算替换后的总长度是否超过 64 KiB | 改为“替换后的总长度在替换前按出现次数复核” |
| 5 | 中 | `docs/19-source-guide.md` 协议节 | 把 `Outcome::Failed(text)` 也归为回填 `"Read denied"`；`provider.rs:81-84` 对 `Content` / `Failed` 都用原文，仅其它状态回退 `"Read denied"` | 改为准确描述 |
| 6 | 中 | `docs/19-source-guide.md` 语言点表 | “每个 `.rs` 文件尾部有 `#[cfg(test)] mod tests`”不实：21 个文件中 13 个有，8 个没有（approval / events / files / lib / main / permissions / provider / repl） | 改为“13 个模块文件尾部”并列出文件 |
| 7 | 低 | `docs/19-source-guide.md` 语言点表 | `Result<T, &'static str>` 举例含 `tools.rs`，该文件没有这个别名；`main` 转退出码的说法不准 | 改引 `edit.rs:12`、`session.rs:10`、`skills.rs:10`，注明 CLI 层与 MCP 错误码 |
| 8 | 低 | `README.md` 文档导航 | 缺 docs 分层索引入口 | 新增 `docs/README.md`，README 挂链并列出文档轮 25 |

## 改后 Review

- 全仓 Markdown 相对路径链接 0 断链（含新增 `docs/README.md` 与 `docs/review/25-doc-round.md`）。
- `README.md` 的 34 个页内锚点全部匹配：52 个 heading 锚 + 显式 `<a name="完整文档">`。
- `README.md` 的 15 条斜杠命令与 `src/editor.rs::COMMANDS` 逐项一致；5 个工具与 `src/tools.rs::REGISTRY` 一致。
- `docs/19-source-guide.md` 的全部 `file:line` 引用都落在对应文件的行数范围内（脚本校验）。
- 数字复核：`cargo test --list` 为 40 单测 + 10 离线集成；Python 清单 139（network 40 / session 28 / edit 27 / providers 15 / skills 14 / mcp 9 / search 6）；合计 189；与 README / 19 一致。
- 本轮只改文档与资源，未改 `src/` 与 `tests/`；无需重跑 `cargo test` / `verify.py`，提交前做 `git diff --check` 与链接复核。
