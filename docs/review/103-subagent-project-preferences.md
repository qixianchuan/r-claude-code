# 103 · 子代理继承 RCC.md 项目偏好复核

日期：2027-01-02 · 版本：`0.3.57` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SUBAGENT-01](../OPEN-ITEMS.md) · 设计稿：[98 · 子代理继承 RCC.md 项目偏好](../98-subagent-project-preferences.md)

## 一、范围

- 目标：让 `Subagent` 子注册表复制父会话已加载的 `RCC.md` 项目偏好（`instructions`），使子请求开头带与父相同的 `Project preferences from RCC.md` 用户消息；父未加载或 `RCC_NO_RCC=1` 时子请求保持只有 `prompt`；不改权限、技能索引、Hooks、审批、预算与子代理其它边界。
- 基线：`master` `3bef4cb`（`0.3.56`）；开发分支 `feat/0.3.57`。
- 生产改动：`src/tools.rs`（`readonly_child` 的 `instructions` 由 `None` 改为 `self.instructions.clone()`）、`src/subagent.rs`（仅模块文档）。
- 测试改动：`src/permissions.rs` 新增 1 个单测 `readonly_child_inherits_the_parent_project_preferences`；`tests/subagent.py` 的 `Subagent.cli` 增加 `env` 透传并新增 1 个端到端用例 `test_subagent_inherits_project_preferences`。
- 文档改动：新增 `docs/98-subagent-project-preferences.md` 与本复核；同步 `docs/27-subagent-v0.md`、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md` 与重新生成的 `THIRD-PARTY.md`。
- 本批规模：Rust 单测 158 → **159**（+1）+ 离线集成 11，Python 256 → **257**（+1，12 个文件），合计 425 → **427**。

## 二、修前失败样本

在 `0.3.57` 代码合入前，用 `0.3.56` 基线 `3bef4cb` 创建干净的分离工作树 `C:/Users/ASUS/Desktop/code/rcc-red-057` 与独立 `CARGO_TARGET_DIR`（`rcc-red-057-target`）构建 debug `rcc`，在主工作树以该二进制运行新增 e2e `Subagent.test_subagent_inherits_project_preferences`：

- 结果：`Ran 1 test in 2.352s`，`FAILED (failures=1)`。
- 错误：`AssertionError: Lists differ: ['user'] != ['system', 'user', 'user']`，发生在 `tests/subagent.py:92` 对子请求 roles 的断言。
- 现象：0.3.56 的 `readonly_child` 固定 `instructions: None`，子请求只有一条 `prompt` 用户消息，没有系统消息，也没有 `Project preferences from RCC.md`；同一用例在 `0.3.57` 代码上通过。

渲染后样本：`AssertionError: Lists differ: ['user'] != ['system', 'user', 'user']`（`tests/subagent.py:92`）。

## 三、风险与决策

1. **父子上下文不一致**：`readonly_child` 此前硬编码 `instructions: None`，父请求带 `Project preferences from RCC.md` 而子请求只有 `prompt`。本批改为复制父 `instructions`，子代理内层 `try_run` 仍经 `context::fit` 走同一模板路径；端到端用例断言父与子请求第 2 条消息完全相同、子读取后历史仍保留该消息。
2. **重新读取磁盘带来的竞态与重复校验**：没有在子代理启动时重新读取 `RCC.md`，只复制父在问题开始时已校验的内存文本；`RCC.md` 的常规文件检查、1..16384 字节限制、`RCC_NO_RCC` 与错误文案全部沿用父注册表构造时的既有逻辑。
3. **顺带注入技能索引会误导子代理**：子注册表没有 `Skill` 工具，`skills` 保持 `None`；用例断言子请求不含 `builtin:rust-review`，工具列表仅 `Read`。
4. **扩大权限或改变审批**：`instructions` 只是上下文消息，`readonly_child` 的只读规则、`target_rules_for`、独立 `DenialTracker`、`Hooks::empty()`、`Bridge::empty()` 均未改动；单测断言子 `Read` 为 Allow 而 `Edit`/`Subagent` 为 Deny。父的 `ask` 规则审批、`remembered` 记忆与 `--allow-subagent` 暴露条件不变。
5. **父未加载时的回归**：父 `instructions` 为 `None` 时子也为 `None`，`context::fit` 不生成系统消息，子请求恰为 `[{"role":"user","content":"<prompt>"}]`；既有用例 `test_subagent_has_fresh_context_same_readonly_snapshot_and_summary`（根目录无 `RCC.md`）无需修改即通过，新用例用 `RCC_NO_RCC=1` 再次钉死该形态。
6. **测试夹具的请求累积**：mock 服务器在同一次测试内累积全部请求，第二次运行前必须清空 `requests`，否则会读到第一次运行的子请求；`Subagent.cli` 透传 `env` 以支持 `RCC_NO_RCC`。

## 四、实现期修正

- **e2e 夹具缺 `env` 参数**：首次运行新用例时 `Subagent.cli()` 不接受 `env`，报 `TypeError: Subagent.cli() got an unexpected keyword argument 'env'`；为 `Subagent.cli` 增加 `env=None` 并透传到 `session.Session.cli`。
- **第二次运行读到旧请求**：`RCC_NO_RCC=1` 分支最初断言 `'Project preferences' unexpectedly found`，原因是 mock 服务器仍保留第一次运行的请求，`requests[1]` 指向旧子请求；在第二次运行前加入 `self.server.requests.clear()` 后通过。生产代码无需修正。
- **版本升级后的 `--locked` 失败**：`Cargo.toml` 改为 `0.3.57` 后 `cargo build --locked` 报 `cannot update the lock file ... because --locked was passed`；执行一次不带 `--locked` 的 `cargo build` 更新 `Cargo.lock` 中 `rcc` 的版本行（1 处），随后 `--locked` 构建通过，`THIRD-PARTY.md` 再次重新生成使版本头为 `rcc 0.3.57`。
- **生成文件与清理**：`THIRD-PARTY.md` 用 `python scripts/third_party.py` 重新生成并通过 `--check`；红灯用分离工作树 `rcc-red-057` 与独立目标目录 `rcc-red-057-target` 已删除，无残留；主工作树未混入基线构建产物。

## 五、结果

| 检查 | 结果 |
|---|---|
| `cargo fmt --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：159 单测 + 11 离线集成 = **170** |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 257 tests in 37.387s`、Release `Ran 257 tests in 35.389s`，均 `OK`；Rust 门禁与 12 文件 Python 全通过 |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；**11324/12115 = 93.47%**（门限 85.0%；0.3.56 为 11298/12088 = 93.46%，+26 覆盖行 / +27 可计行）；coverage 轮 Python `Ran 257 tests in 42.051s` `OK` |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` = `rcc 0.3.57`；`rcc.exe` **10,795,520 字节（10.30 MiB）**（0.3.56 10,796,544 字节 / 10.30 MiB，−1,024 字节） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses |
| 链接检查 | checked 1596 local links/anchors in 208 files; broken: 0 |
| 修前失败样本 | `Ran 1 test in 2.352s`，`FAILED (failures=1)`，`AssertionError: Lists differ: ['user'] != ['system', 'user', 'user']`（`tests/subagent.py:92`）；0.3.57 通过 |
| 定向用例 | 新单测通过；`python tests/subagent.py` 8 项 `Ran 8 tests in 0.591s` `OK` |
| 本批测试账 | Rust 159 + 11 + Python 257 = **427**（0.3.56 为 425） |

## 六、未实测与边界

- 继承的是父在问题开始时加载的 `RCC.md` 文本快照，子代理运行期间磁盘变化不反映到父或子；`--trust-rcc` 显式指定的 `RCC.md` 与自动发现同样继承，未新增子代理专用开关。
- 项目偏好只是上下文消息，不扩大子代理的文件快照或工具集，也不替代 `--rules`；子代理对 `RCC.md` 的遵循程度取决于模型，本批只用回环合成服务验证消息形态，不验证模型是否遵循偏好。
- 技能索引、项目 Hooks、MCP、父会话 `Pair`/历史仍不进入子代理；异步/并发/worktree、模型或工具子集选择、结构化返回、输入/输出 token 拆分仍不在本批范围，继续保留在 SUBAGENT-01。
- 未用真实模型验证；全部端到端使用回环合成模型服务与脚本化工具调用，符合本仓库离线验收口径。Linux/macOS 未在本地复跑，仅依赖跨平台 Rust 代码与 CI 配置；本批结论限定为 Windows 11 x86_64 MSVC 本地实测。
