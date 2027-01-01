# 74 · 文档轮 2 复核（README 中英文提升）

日期：2027-01-01 · 版本：`0.3.30`（不改产品代码、不改版本号）· 基线：`e0ad340`

对应需求：用户「做一轮文档提升，中文，英文」。上一个文档轮见 [25](25-doc-round.md)。

## 改前评审

- **范围**：`README.md` 与 `README.en.md` 为主；顺带统一 4 份文档里 Linux 临时目录的路径分隔符，并把「macOS job 被取消」的判读写进 [67](../67-github-actions-matrix.md)。不动源码、测试与版本号。
- **方法**：两份 README 从头到尾通读；每条数字与陈述对照源码（`hooks.rs`、`mcp/mod.rs`、`permissions.rs`、`tools.rs`、`main.rs` 的 USAGE、`config.rs`、`provider.rs`、`scripts/verify.py`、`tests/` 目录）或实际命令输出核实；新增的命令示例用 release 二进制实跑；本地链接与锚点用一次性脚本检查（GitHub 风格 slug，跳过代码围栏）。
- **风险 1：把只在路线图里出现过的功能写错**。决策：只写源码里能逐条核实的字段与数值；审计字段以 `append_audit` / `append_result_audit` / `tools.rs::precheck` 三处为准。
- **风险 2：英文 README 扩写后与中文口径漂移**。决策：英文只做入口级摘要（精选环境变量、退出码、状态目录、已知边界），完整表格仍指向中文 README 并明确说明。
- **风险 3：纯文档提交再次遇到 macOS runner 取消**。决策：CI 结论以 job 的步骤列表与注解为准，判读方法写进文档。

## 改前发现（均已修正）

1. 测试数字过时：`cargo test` 注释写「单测 108」（实为 118，Linux/macOS 111）；Python 套件写「220 项」（实为 225）；已知限制里写「220 tests，1 个跳过」（实为 Ubuntu 3 个、macOS 4 个）。
2. Python 测试文件清单只列 8 个，缺 `hooks.py`、`rules.py`、`mcp_stdio.py`、`subagent.py`。
3. 沙箱结果首行仍写 `sandbox: job-object`（`0.3.29` 起是 `job-object+low-integrity`）。
4. 功能一览「安全与权限」一行没有 Low 完整性与临时目录重定向。
5. Hooks 边界写「stdin 字段超限会截断且无截断标记」（`0.3.24` 起末尾带 `…[truncated]`）。
6. MCP stderr 写「采集 2 KiB 尾部、仅协议 / 调用失败输出」（`0.3.22` / `0.3.23` 起是前 1 KiB + 后 1 KiB，且含超时 / 取消）。
7. `Read` 规则「不会自动扩大到 Glob/Grep」漏了 `0.3.25` 的 Deny 传播。
8. `--rules-audit` 的表格行与说明段停在 `0.2.14` 的字段集，缺 `phase` / `rule_source` / `rule_match` / `status` / `approval`、`<FILE>.lock` 侧车锁与 `RCC_AUDIT_ROTATE_BYTES`（环境变量表里也没有这个变量）。
9. `sessions prune --dry-run`（`0.3.18` / `0.3.19`）在斜杠命令表与快速示例里缺席。
10. 目录里两个锚点失效（`上下文预算与本地摘录`、`项目 Hooks（v0）`，标题早已改为「上下文预算与压缩（三级级联）」「项目 Hooks（v0.3）」）。
11. 文档导航：审查索引写「01–29」（实到 73）；权威层表格中间夹了一行列表项导致表格在该处断开；设计文档 58–71 在导航列表里缺席（只在路线图里有链接）。
12. 逐版本复核一段 45 行没有列表标记，渲染成一整段文字；`0.3.27`–`0.3.30` 四条排在 `0.3.26` 之后顺序倒置。
13. 架构图没有 `sandbox.rs`、`hooks.rs`、`subagent.rs`；目录与文件表没有 `<DIR>/.rcc/rules.json`、`<root>/.rcc-sandbox-tmp` 与审计文件。
14. 英文 README：缺环境变量、退出码、状态目录，以及明文存储 / `RCC.md` 外发 / 无重试 / token 估算等已知边界；命令示例没有 `--dry-run`、技能、子代理、`mcp call`；没有列出 17 条斜杠命令。
15. Linux 段落的临时目录写成 Windows 分隔符 `<root>\.rcc-sandbox-tmp`：`README.md` 的 `--allow-shell` 表格行与路线图、`README.en.md`、[03](../03-acceptance.md)、[41](../41-roadmap.md)、[OPEN-ITEMS](../OPEN-ITEMS.md) 的 SH-01 行、[00-index](00-index.md) 的 0.3.30 段。Windows 段落保留反斜杠。

## 改后复核

- **链接**：`README.md`、`README.en.md` 与 `docs/` 下全部文档共 151 个文件、1183 个本地链接与锚点，0 断链。同一脚本在改前 HEAD 的 `README.md` 上报出第 10 条的两个坏锚点，对「文件不存在」「跨文件锚点不存在」「页内锚点不存在」三类反例也都能报出。
- **命令实跑**（release `0.3.30`）：`rcc sessions prune 5 --dry-run` 在空目录输出 `Would remove 0 sessions (kept 0, skipped 0 busy)`、退出码 0；`rcc mcp call demo.echo hello` 输出参数预览与六位码，EOF 拒绝、退出码 2；`rcc skills` 列出两条内置技能。
- **英文新增陈述逐条对照源码**：`redirect(Policy::none())` + `no_proxy()`（`provider.rs`）；地址只允许 HTTPS 或回环 IP 的 HTTP（`config.rs`）；`RCC_TIMEOUT_SECONDS` 1..600、`RCC_CONTEXT_TOKENS` 1024..2000000、`RCC_AUDIT_ROTATE_BYTES` 0 或 1024..=1073741824。
- **复核时补的一处**：审计 `rule_source` 的取值除 `cli` / `project` / `user` 外，源码里还有 `base`（未命中规则）与 `repeated_denial`（连续拒绝计数触发）；初稿只写了前四个，已补全。

## CI 观察（本轮起因之一）

用户转来「CI: Some jobs were not successful」邮件。核对 Actions API：run `53004100764`（`73e5cfd`）与 run `53062650117`（`e0ad340`）都是 Ubuntu 通过、`verify (macos-latest)` **Cancelled**，注解为 `The job was not acquired by Runner of type hosted even after multiple attempts` 与 `Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times`；job 没有 runner、没有任何步骤执行，排队约 15 分钟后被取消（后者 00:31:28Z 创建、00:46:30Z 取消）。两次提交只改文档，代码分别与两平台通过的 run `53003345666`、`53061354542` 相同。**这不是回归**：判读方法是看 job 的步骤列表——为空且注解如上，重跑即可；有步骤执行且失败才是真实失败。已写进 [67](../67-github-actions-matrix.md) 与两份 README。本轮提交同样可能遇到这一情况。

## 未做

- 英文 README 没有扩成中文 README 的全量翻译（沿用「英文为入口摘要」的既有约定）。
- 路线图末尾的「已落地」长行是一条刻意保留的时间线，没有重排。
- workflow 未改：没有加 Windows job，也没有为 macOS 加重试；runner 容量问题只能重跑。

## 结论

通过。纯文档改动，354 测试、92.50% 覆盖与版本号不变；两份 README 的数字与陈述已与 `0.3.30` 源码对齐，15 项改前发现全部修正。
