# 93 · Subagent 规则 `ask` 审批复核

日期：2027-01-02 · 版本：`0.3.47` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)；设计稿：[88 · Subagent 规则的 `ask` 审批](../88-subagent-ask-rules.md)。

## 一、范围

- 实现：`src/permissions.rs` 允许 `Subagent` 使用 `ask` 并更新错误串与 ask-read/ask-glob 预期；`src/tools.rs` 新增 `prepare_subagent`；`src/main.rs` 的 Subagent 执行分支接入审批，并同步 `USAGE` 两处帮助；`src/approval.rs` 未改。
- 范围边界：只扩展 `ask` 的可用工具集合到 `Subagent`；默认 `--allow-subagent` 的 `Allow` 行为、规则匹配/合并/下限、只读子注册表、审计字段与子代理内部循环都不变；`Read`/`Glob`/`Grep`/`Skill` 仍拒绝 `ask`。
- 测试：`src/permissions.rs` 新增 1 个单测 `subagent_ask_rules_match_prompts_without_changing_the_child`；`tests/subagent.py` 新增 e2e `test_subagent_ask_rule_requires_confirmation`（批准与拒绝两路）。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.47`；`THIRD-PARTY.md` 头行重新生成；分支 `feat/0.3.47`，基线 `a3ffdf2`（`0.3.46`）。

## 二、修前失败样本

- `0.3.46` 的规则解析在 `decision == Decision::Ask` 且工具不在 `Edit`/`Write`/`Shell`/`Mcp` 中时返回 `Ask is only supported for Edit, Write, Shell and Mcp rules`。新 e2e 的 `--rules` 含 `{"tool":"Subagent","match":"summarize *","decision":"ask"}`，在旧实现会在任何模型请求前以退出码 2 失败（stderr 为上述错误），不会打印 `SUBAGENT` 预览或 `Confirm` 行；新单测的 `registry(...).unwrap()` 也会因同一错误失败。
- `0.3.46` 的 Subagent 执行分支只走 `precheck` → `readonly_child` → `subagent::run`，不存在每个调用的 `prepare_subagent` 或 prompt 预览，批准与拒绝两路的请求数断言（3 与 2）在旧实现都无从成立。
- 以上修前失败由 `0.3.46`（`a3ffdf2`）代码路径对照推演，未单独重建旧版本二进制复跑；0.3.47 上对应单测与 e2e 均已通过。

## 三、风险与决策

1. 安全收益与范围：`Subagent` 会新增模型请求并消耗父会话用量，把 `ask` 扩到它能提供逐 prompt 确认；只读工具在并行批中执行，保持拒绝 `ask`，不改变并发/取消架构。
2. 审批位置：在主执行分支 `precheck` 之后、`subagent::run` 之前，用 `decision_call` 的最终决策决定是否询问；与 `MCP`/`Shell` 的 `prepare_*` 形态一致，`finish` 统一写结果审计；被拒绝时不进入子代理，故子用量与子请求都为零。
3. 预览安全：换行/回车先折叠为空格，控制字符与双向控制符经 `edit::visible` 转义；按字符数截断到 512 并附加原 UTF-8 字节数，避免终端注入与刷屏。
4. 确认码绑定：`approval::confirm("subagent:{prompt}")` 使用完整原 prompt 派生六位码，预览截断不改变码；错误输入/EOF 为 `Declined`，增强终端取消为 `Approval cancelled` → `Outcome::Cancelled`。
5. 默认行为兼容：`prepare_subagent` 在 `!approve`（即决策为 `Allow`）时立即返回，不打印任何内容也不读取 stdin，`--allow-subagent` 既有调用与脚本输出不变。
6. 权限边界不变：规则不越过 CLI 硬下限；`readonly_child()` 仍只保留 Read/Glob/Grep 的基线与目标规则，子代理内不能递归调用 `Subagent`，父层 `ask` 规则不改变子注册表。
7. 帮助文档同步：`USAGE` 的 `--allow-subagent` 行说明 `ask` 预览与确认，`--rules` 行列出 `Ask` 现支持的五种工具并注明另外四种仍拒绝；旧版本快照文档（27、29 号）只追加后续变更说明。

## 四、实现期修正

- 首次全量验证（后台 job `pwsh-53c22d07aed74eda`）在 `cargo fmt --check` 失败（输出 `VERIFY_EXIT=1`，差异位于 `src/main.rs` 与 `src/permissions.rs` 的格式），后续步骤未执行；执行 `cargo fmt`（`FMT_EXIT=0`）后重启全量验证（job `pwsh-f8d51fa94b6843c6`）得到 `VERIFY_EXIT=0`。无行为修改。
- 版本升级先用 `cargo check --offline --all-targets` 刷新 `Cargo.lock`；随后 `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked`（142 单测 + 11 集成）通过；`tests/subagent.py` 单跑 7 项通过（0.527s）。
- `THIRD-PARTY.md` 因版本头漂移以 `python scripts/third_party.py` 重生成，`--check` 随之为 OK（仅首行版本变化）。
- 文档同步时发现 `README.md` 环境变量表缺少前几批的 `RCC_NO_PROJECT_RULES` 与 `RCC_AUDIT_ROTATE_GENERATIONS` 两行（英文版已有 generations 行），本批一并补齐；不影响代码行为。

## 五、结果

- Rust：142 个单测 + 11 个离线集成 = 153（0.3.46 为 141 + 11 = 152），`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 243 项（0.3.46 为 242，+1 条 e2e，`subagent` 由 6 增至 7）；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 243 tests ... OK`（31.663s / 31.458s）；`scripts/coverage.py` 再跑一轮 `Ran 243 tests ... OK`（41.823s）。
- 覆盖率：`scripts/coverage.py` 通过，`10259/11022 lines; required 85.0%` = 93.08%（0.3.46 为 10214/10965 = 93.15%）。
- Release：`rcc --version` → `rcc 0.3.47`；`target/release/rcc.exe` 10,855,936 字节（10.35 MiB；0.3.46 为 10,800,128 字节 / 10.30 MiB）。
- 合计测试 396 项（Rust 153 + Python 243）。
- `python scripts/third_party.py --check`：`THIRD-PARTY.md` 头行 `rcc 0.3.47`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses。
- 新 e2e：批准路径退出码 0、stdout `outer final`、3 个请求且内层 `messages` 恰为 `summarize a.txt`；拒绝路径退出码 0、stdout `outer final`、2 个请求且外层第二条消息序列化含 `Declined`。

## 六、未实测与边界

- 未重建 `0.3.46` 二进制复跑修前失败样本；修前差异依据旧解析错误串与旧执行分支推断，新行为的正反用例均已在 0.3.47 实测。
- `ask` 仍不支持 `Read`/`Glob`/`Grep`/`Skill`；规则只按 prompt glob，不解析子任务语义；确认是一次 `Subagent` 调用级别，不对子代理内部请求或工具逐个确认。
- 预览只显示前 512 个字符与原 prompt 字节数，超出部分不可见但确认码绑定完整 prompt；默认/显式 `Allow` 不展示预览也不询问。
- 非 TTY 审批期间 Ctrl+C 锁存到下一 await 属于既有全局取消边界，本批未对 `Subagent` 单独探测；新增 e2e 仅覆盖非 TTY 确认，TTY `editor::confirm` 复用既有路径未单独新增用例。
- 仅在 Windows 11 x86_64 MSVC 本地实测；Linux/macOS 未原生运行本批测试，依赖同一份 Rust 单元与跨平台 Python 套件。
