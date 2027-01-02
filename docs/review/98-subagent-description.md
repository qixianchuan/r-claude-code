# 98 · 子代理可选 description 标签复核

日期：2027-01-02 · 版本：`0.3.52` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SUBAGENT-01](../OPEN-ITEMS.md)；设计稿：[93 · 子代理可选 description 标签](../93-subagent-description.md)。

## 一、范围

- 实现：`src/lib.rs` 的 `ToolInput::Subagent` 增加 `description: Option<String>`；`src/tools.rs` 同步严格解析、校验（trim 后非空、≤120 Unicode 字符、无控制字符）、`wire_args`、`Subagent` schema 与审批预览；权限 `target_of`/拒绝计数、`hook_input` 与 `subagent::run` 仍只使用 `prompt`。
- 测试：`src/tools.rs` 新增 1 个单测 `subagent_description_schema_and_wire_roundtrip`，扩展 `subagent_parse_and_batch_guard`；`src/permissions.rs` 的 `subagent_ask_rules_match_prompts_without_changing_the_child` 增加带标签的匹配断言；`tests/subagent.py` 在既有 7 项中补 schema、Ask 预览与带 `description` 调用断言。Rust 单测 148 → 149，Python 保持 250。
- 文档：新增设计稿 93 与本复核 98；更新 `docs/27-subagent-v0.md` 后续变更说明、`docs/OPEN-ITEMS.md`（SUBAGENT-01）、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md`；`THIRD-PARTY.md` 头行重新生成。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.52`；分支 `feat/0.3.52`，基线 `582a0eb`（`0.3.51`）。

## 二、修前失败样本

- `0.3.51` 的解析结构只有 `struct SubagentArgs { prompt: String }` 且带 `#[serde(deny_unknown_fields)]`；`{"prompt":"summarize a.txt","description":"Summarize the file"}` 会因未知字段在 `tools::parse` 失败，整个调用被判参数非法。
- 修前 schema 的 `Subagent.parameters.properties` 只有 `prompt`，模型看不到可用的标签字段；`prepare_subagent` 只打印 `SUBAGENT` 与 prompt 行，Ask 预览没有标签。
- 新版同一带 `description` 的调用通过解析与 schema 校验；Ask 预览在 `SUBAGENT` 后输出 `description Summarize the file` 再接原 prompt 行；规则匹配仍只看 `prompt`。
- 本批未单独重建 `0.3.51` 二进制复跑该样本；修前失败结论来自旧 `SubagentArgs` 的 `deny_unknown_fields` 与旧 schema/预览代码路径。

## 三、风险与决策

1. 兼容性：`description` 为可选字段，`#[serde(default)]` 缺省为 `None`；`wire_args` 仅在 `Some` 时输出，`None` 时精确返回 `{"prompt":...}`。旧调用、审批 token 与 schema 必填项不变，避免必填标签破坏既有客户端。
2. 权限身份不扩散：`target_of` 的 `ToolInput::Subagent { prompt, .. } => prompt`、`DenialTracker::key`、`hook_input` 与 `subagent::run` 的解构都只取 `prompt`；标签不进入 `allow/ask/deny` 匹配、连续拒绝计数、Hook 输入或子代理 prompt。这样标签不能改变规则结果，也不能借 `prompt` 匹配或审批流程夹带额外指令。
3. 标签只在审批预览展示：`prepare_subagent` 在 `approve=false` 时直接返回；只有 `Some(description)` 才在 `SUBAGENT` 后追加 `description <edit::visible(description)>`，随后接原有有界 prompt 预览与完整 prompt 的确认标签。`Allow` 路径不打印标签，子代理也看不到标签，不增加子请求 token。
4. 输入约束：解析器要求 `description` trim 后非空、`chars().count() <= 120` 且不含 `char::is_control`；schema 提供 `type: "string"`、`maxLength: 120`。保留原字符串不规范化；展示经 `edit::visible` 转义双向控制符，拒绝控制字符避免换行/NUL 注入。
5. Prompt 路径保持原样：`prompt` 仍为 trim 后非空、≤4096 字节、无 NUL；预览仍折换行、转义、512 字符截断附原字节数；审批确认仍使用 `subagent:{prompt}`。未顺带修改 0.3.47 的 `ask` 行为或子代理 4 轮预算。
6. 不新增配置或依赖：不引入环境变量、配置键或 Cargo 依赖；只同步版本与文档。
7. 测试锁定：单测验证 `None`/`Some` 的 wire/schema 与 120 字符边界、拒绝样本、批量守卫；权限单测验证规则只看 prompt 且子注册表仍拒绝；Python e2e 验证 Ask 预览含标签且批准路径仍启动子代理。

## 四、实现期修正

- 新单测 `subagent_description_schema_and_wire_roundtrip` 首版用空参数构造 registry，触发了 registry 的用法错误；改为创建临时目录、写入 `a.txt`，并传入 `--root <dir> --allow-read a.txt --allow-subagent` 后通过。生产实现未因该测试失败改动。
- `python scripts/third_party.py --check` 首跑失败，报 `THIRD-PARTY.md is out of date; regenerate it with: python scripts/third_party.py`；执行 `python scripts/third_party.py` 将头行同步到 `rcc 0.3.52` 后，`--check` 通过。
- 全量门禁与聚焦测试通过后未再修改生产代码；`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`python scripts/verify.py`、`python scripts/coverage.py` 均全绿。

## 五、结果

- Rust：149 个单测 + 11 个离线集成 = 160（0.3.51 为 148 + 11 = 159，本批 +1 个单测）；`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 250 项（与 0.3.51 相同；`tests/subagent.py` 仍为 7 项，只增强既有断言）；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 250 tests ... OK`（58.305s / 58.553s），`VERIFY_EXIT=0`；`scripts/coverage.py` 再跑一轮 `Ran 250 tests ... OK`（77.376s），`COVERAGE_EXIT=0`。
- 覆盖率：`scripts/coverage.py` 门禁通过，`10713/11489 lines; required 85.0%` = 93.25%（0.3.51 为 10601/11376 = 93.19%）。
- Release：`rcc --version` → `rcc 0.3.52`；`target/release/rcc.exe` 10,799,616 字节（10.30 MiB；0.3.51 为 10,833,920 字节 / 10.33 MiB）。
- 合计测试 410 项（Rust 160 + Python 250）。
- `python scripts/third_party.py --check`：`THIRD-PARTY.md` 头行 `rcc 0.3.52`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses。
- 链接检查：`checked 1493 local links/anchors in 198 files; broken: 0`。
- 新增/增强测试覆盖：缺省与带标签的解析、120 个中文字符、空白/超长/换行/NUL/类型/未知字段拒绝、schema 与 wire 回环、规则只看 prompt、Ask 预览显示标签。

## 六、未实测与边界

- 仅在 Windows 11 x86_64 MSVC 本地实测；Unix 未在本机原生运行。
- `description` 只是模型提供的短标签，未经事实验证，不能替代人类阅读 prompt；它只在 `Ask` 审批预览出现，`Allow` 路径不显示，子代理上下文也看不到。
- 未用真实模型验证模型是否会稳定产出或省略该字段；协议 JSON Schema 提供约束与说明，解析器再做严格校验。
- JSON Schema 只约束类型与 `maxLength: 120`；空白串、控制字符与 NUL 的拒绝在解析器内实现。`description: null` 被 serde 的 `Option` 视为省略（`None`），schema 未声明 null；严格客户端应省略字段。
- 长度按 Unicode 标量值计数，不按字节或字素簇；合法标签保留首尾空白。
- 本批仅覆盖解析、schema/wire 与审批预览，没有新增标签存储、审计字段或独立展示面；`description` 不改变权限、拒绝计数、Hook 输入、审批 token 与子代理 prompt。
- 其余 SUBAGENT-01 边界保持不变：同步单调用、无后台/异步/并发/worktree、无模型或工具子集选择、无结构化返回、非 OS/进程隔离。
- 未新增 Python 用例，只在既有 e2e 增加断言，因此 Python 测试数保持 250；`verify.py` 的 Linux/macOS CI 本轮未重跑。
