# 89 · 文档轮 3 复核（README 中英文提升）

日期：2027-01-02 · 版本：`0.3.43` · 平台：Windows 11 x86_64 MSVC（本地实测）· 基线：`1d3ae7d`（`0.3.42`）

对应需求：用户「做一轮文档提升轮，中文，英文」与「看看项目的gitee和github同步了吗」。上一轮见 [74](74-readme-round.md)。本轮同时把 0.3.43 的 code review 发现（`chat` 入口 `--trust-rules` 守卫）与最终验证数字写进文档，源码修复与 e2e 见 [88](88-project-rules-auto-discovery.md)。

## 改前评审

- **范围**：`README.md`、`README.en.md` 与索引层（`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`）、设计 [84](../84-project-rules-auto-discovery.md) 与复核 [88](88-project-rules-auto-discovery.md)；不改 `src/`、`tests/` 与版本号。
- **方法**：两份 README 从头通读；每条数字与陈述对照 `scripts/verify.py` / `scripts/coverage.py` 最终输出、`src/` 与测试集合核实；本地链接与锚点用一次性脚本检查（GitHub slug，emoji 丢弃，跳过代码围栏）。
- **风险 1：code review 的修复未进最终验证**。决策：修复后重跑 `scripts/verify.py` 与 `scripts/coverage.py`，以本次输出（Python 239、合计 388、92.97%、release 10,717,696 字节）为准，不在旧数字上改文档。
- **风险 2：英文 README 与中文口径漂移**。决策：英文只补 Known boundaries 两条（权限规则 v1、取消边界）与数字，不扩成全文翻译（沿用「英文为入口摘要」的既有约定）。

## 改前发现（均已修正）

1. 数字过时：`README.md` 徽章、质量纪律、数字速览、项目状态、质量与演进、`verify.py` 说明、审查列表；`README.en.md` 徽章、verify 说明、Quality、Numbers —— 387/238 → 388/239、92.88% → 92.97%、9946/10708 → 9958/10711、10.33 MB → 10.22 MB。
2. `README.md:579` 权限规则边界句中「隐式项目发现仅 deny-only（…）、allow-always；」语句残缺，改为「…；不支持 `allow-always` 交互记忆；」。
3. `README.md:580` 仍以「取消有边界（CR-008）」指向 OPEN-ITEMS，而 CR-008 已于 0.3.41 关闭并从 OPEN-ITEMS 移除；改写为现状（写入提交开始后不可抢占、同步步骤期间 Ctrl+C 锁存到下一 await、退出码 130、增强终端即时取消）并指向 [82](../82-cancel-race-tests.md)。
4. `README.md:682` 文档导航的 OPEN-ITEMS 清单仍列 `CR-008`。
5. `README.md:685` 审查索引写「01–74 专题与复核结论」，实际已到 89（本轮新增 89）。
6. `README.md:93` 质量与演进只列到 75 号，缺 76–88。
7. `README.md:400` `Skill` 行「普通聊天/只读/文件快照/MCP/子代理父模式提供，编辑/Shell 模式关闭」易误读为子代理也提供；补「子代理内部不提供」。
8. `README.md:570` 把 `0.3.30` 的「229 tests」写成当前 CI 规模；改为「`0.3.30` 当时 229 tests」。
9. 英文 README Known boundaries 缺中文版已列的「权限规则 v1 边界」与「取消边界」两条；补为两条 bullets。
10. `docs/84` 未记录 `repl` 入口在 `--trust-rules` 下跳过自动发现这一守卫；`tests/rules.py` 行未列 chat e2e。
11. `docs/review/88` 未记录 code review 发现与修复，结果数字停在首轮验证（238 / 387 / 9946/10708 / 10,838,016 字节）。
12. `docs/03-acceptance.md` 0.3.43 条目未含 chat 修复与最终数字。
13. `docs/README.md` 维护规则同步口径停在 387 / 92.88%，复核表缺文档轮 3。
14. `docs/review/00-index.md` 0.3.43 结论行数字停在 238 / 92.88%，缺 code review 修复，且没有文档轮 3 节。

## 改后复核

- 链接与锚点：`README.md`、`README.en.md` 与 `docs/` 下全部 Markdown 共 180 个文件、1369 条本地链接，0 断链（脚本跳过代码围栏；首版朴素 slug 把 emoji 计入报 13 条假阳性，按 `unicodedata` 字母/数字/组合类保留、符号丢弃后归零）。
- 数字来源：`python scripts/verify.py` 退出 0 —— Rust **138 单测 + 11 离线集成 = 149**，Python **239**（12 个文件，Debug 与 Release 两轮各 `Ran 239 tests ... OK`）；`python scripts/coverage.py` 退出 0 —— `Coverage gate passed: 9958/10711 lines; required 85.0%`（**92.97%**）；Release `rcc 0.3.43` 输出 `rcc 0.3.43`，**10,717,696 字节（10.22 MiB）**。
- 中文/英文两份 README 的徽章、速览、Quality、Numbers 与 `docs/README.md` 同步口径逐项对照验证输出一致；`grep` 复核旧数字 387/238/92.88/9946/10708/10.33 仅剩历史条目（各批复核记录与 0.3.42 及更早路线图）。
- `docs/03-acceptance.md` 0.3.43 条目与 `docs/review/88` 的「五、结果」与验证输出一致。
- 本轮文档提交前用 `git diff --check` 与上述链接脚本复核；纯文档改动不重跑 Rust 测试，验证输出来自包含 code review 修复的同一提交树。

## 未做

- 英文 README 未扩成中文 README 的全量翻译（沿用「英文为入口摘要」约定）。
- 未改产品行为：0.3.43 的 `chat` 入口修复只加守卫与 e2e（代码改动见 [88](88-project-rules-auto-discovery.md)），`doctor` 与 `lib.rs` 直跑路径仍不自动发现项目规则。
- workflow 未改；Gitee CI 结果仍未核对（REL-01），提交后核对 github/gitee 两远端是否同步到本轮合并提交。

## 结论

通过。文档轮 3 共 14 项改前发现全部修正；两份 README 与索引层的版本、测试数、覆盖率、release 大小均与 0.3.43 最终验证输出一致，链接 0 断链。