# 98 · 子代理继承 RCC.md 项目偏好（SUBAGENT-01）

日期：2027-01-02 · 版本：`0.3.57` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · SUBAGENT-01](OPEN-ITEMS.md)。只读同步子代理 v0（见 [27](27-subagent-v0.md)）在派生子注册表时固定写入 `instructions: None`，因此父会话通过 `--root` 自动加载的 `RCC.md` 项目偏好从不进入子请求；本批让子注册表复制父已加载的 `instructions`，使子代理在同一份项目偏好下工作。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | 父会话 `--root` 目录存在 `RCC.md` 时，父请求以 `Project preferences from RCC.md` 用户消息开头，而 `Subagent` 子请求只有 `prompt` | 子代理在缺少项目约定（语言、风格、目录说明）的上下文里工作，父依赖 `RCC.md` 约束的输出在子代理摘要里失真；同一问题内父子上下文不一致 |
| 2 | `readonly_child` 对 `instructions` 硬编码 `None`，只有 `files`/`project`/只读规则从父派生 | 即使父显式信任并加载了 `RCC.md`，也没有任何开关能让子代理看到它；用户只能在 `prompt` 里手工复制项目约定 |
| 3 | 若改为在子代理启动时重新读取磁盘上的 `RCC.md`，或把父的技能索引一并注入 | 重新读取会绕开父在问题开始时完成的校验（常规文件、1..16384 字节）并引入磁盘竞态；注入技能索引会让子代理看到它无权调用的 `Skill` 工具说明 |

## 二、行为

1. **子注册表复制父已加载的 `instructions`**。`Registry::readonly_child` 把 `instructions: self.instructions.clone()` 写入子注册表，其余派生规则不变：`files`/`project` 复制父值，`Read`/`Glob`/`Grep` 仅在父决策为 `Allow` 时允许，`Edit`/`Write`/`Shell`/`Subagent` 仍为默认 Deny，`skills` 仍为 `None`，不运行项目 Hooks，`target`/`shell` 为 `None`，审计关闭。
2. **子请求开头与父带同一份项目偏好消息**。子代理内层 `try_run` 仍通过 `context::fit(body, History::default(), window, registry.instructions.as_deref(), registry.skill_index())` 组装请求：`instructions` 存在时生成 `{"role":"user","content":"Project preferences from RCC.md:\n<text>"}` 作为第一条用户消息，随后才是子 `prompt`；`skills` 为 `None`，因此不追加技能索引。
3. **父未加载时子请求保持原样**。父注册表 `instructions` 为 `None`（目录无 `RCC.md`、未传 `--root`、或设置 `RCC_NO_RCC=1`）时，子注册表也为 `None`，子请求仍恰好是 `[{"role":"user","content":"<prompt>"}]`，与 0.3.56 完全一致。
4. **不重新读取磁盘，沿用父的校验结果**。`RCC.md` 的读取、常规文件检查、大小限制与 `RCC_NO_RCC` 开关仍只在父注册表构造时执行一次；子代理只复制内存中的文本，不新增 I/O、不改变错误文案，也不改变父请求自身。
5. **权限与隔离边界不变**。项目偏好只是上下文消息，不授予任何文件、Shell、写或递归权限；子注册表的只读规则、独立拒绝计数、父 Hooks 只看到外层 `Subagent` 调用、子请求 token 计入父 `/usage` 等语义均未改动。
6. **CLI 与规则口径不变**。没有新增开关；`--allow-subagent` 的暴露条件、`Subagent` 参数（`prompt` 必填、`description` 可选）、`ask` 规则审批与 `remembered` 记忆全部沿用 0.3.52～0.3.56 的行为。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` | 通过，无格式差异 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：**159 个单测 + 11 个离线集成 = 170**（0.3.56 为 158 + 11 = 169；新增 1 个 permissions 单测 `readonly_child_inherits_the_parent_project_preferences`） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 257 tests in 37.387s`、Release `Ran 257 tests in 35.389s`，均 `OK`（12 个 Python 文件，0.3.56 为 256 项；`tests/subagent.py` 新增 1 项） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 **11324/12115 = 93.47%**（门限 85%；0.3.56 为 11298/12088 = 93.46%），coverage 轮 Python `Ran 257 tests in 42.051s` |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.57`；`target/release/rcc.exe` **10,795,520 字节（10.30 MiB）**（0.3.56 为 10,796,544 字节 / 10.30 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses（版本头随 0.3.57 重新生成） |
| 链接检查 | checked 1596 local links/anchors in 208 files; broken: 0 |
| 定向用例 | 新单测通过；`python tests/subagent.py` 8 项 `Ran 8 tests in 0.591s` `OK` |
| 修前失败样本 | 0.3.56 基线 `3bef4cb` 分离工作树构建 debug 二进制运行新 e2e：`Ran 1 test in 2.352s`、`FAILED (failures=1)`、`AssertionError: Lists differ: ['user'] != ['system', 'user', 'user']`（`tests/subagent.py:92`）；0.3.57 通过 |

## 四、为什么不是别的做法

- **复制父内存中的 `instructions`，而不是让子代理重新读取 `RCC.md`**：父在问题开始时已经按既有规则校验并加载了 `RCC.md`（常规非链接文件、1..16384 字节、`RCC_NO_RCC` 开关、`--trust-rcc` 路径）。复制同一份文本保证父子看到的内容完全一致，不引入第二次磁盘读取的竞态与额外失败点，也不需要为新读取定义新的错误文案。
- **只复制 `instructions`，不复制技能索引**：子注册表没有 `Skill` 工具，注入技能索引会让模型看到无法调用的工具说明并可能浪费内层 4 轮预算；项目偏好与技能索引在 `context::fit` 中是两个独立参数，本批只动前者。
- **在 `readonly_child` 一处派生，而不是在 `subagent::run` 或 `main` 里临时拼接**：子注册表是子代理所有请求、权限与 Hooks 的唯一来源；在派生处写入 `instructions` 让 `context::fit` 走与父相同的模板路径（`SYSTEM` 系统消息 + 偏好用户消息），无需在调用方重复组装逻辑，也不影响父请求。
- **不新增开关（如 `--subagent-rcc`）**：父已经通过 `--root` 自动加载与 `RCC_NO_RCC` 表达了是否使用项目偏好；子代理继承同一决定是最小且无歧义的选择，新增开关只会增加组合状态与文档负担。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/tools.rs` | `Registry::readonly_child`：`instructions: self.instructions.clone()`（此前 `None`）；其余字段派生规则不变 |
| `src/subagent.rs` | 模块文档注明“same read-only snapshot and the same `RCC.md` project preferences”；`run` 逻辑不变，仍以 `context::History::default()` 起步 |
| `src/permissions.rs` | 新增单测 `readonly_child_inherits_the_parent_project_preferences`：临时目录写入 `a.txt` 与 `RCC.md`（`project note`），父 `instructions` 与子 `instructions` 均为 `Some("project note")`，子 `Read` 为 Allow、`Edit`/`Subagent` 为 Deny、`skills` 为 `None`；删除 `RCC.md` 后父子均为 `None` |
| `tests/subagent.py` | `Subagent.cli` 增加 `env=None` 透传；新增 `test_subagent_inherits_project_preferences`：根目录写入 `RCC.md`（`answer in project style`），父与子请求的第 2 条消息均为 `Project preferences from RCC.md:\nanswer in project style`，子请求 roles 为 `[system, user, user]`、不含 `builtin:rust-review` 技能索引、工具仅 `Read`，子读取后 roles 为 `[system, user, user, assistant, tool]`；`RCC_NO_RCC=1` 时子请求恰为 `[{"role":"user","content":"summarize a.txt"}]` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.56` → `0.3.57` |
| `THIRD-PARTY.md` | 由 `python scripts/third_party.py` 重新生成版本头，`--check` 通过 |

## 六、验收条件

- 父 `--root` 目录存在合法 `RCC.md` 且未设置 `RCC_NO_RCC` 时，子代理请求的第 1 条消息为系统消息、第 2 条为与父相同的 `Project preferences from RCC.md` 用户消息、第 3 条为 `prompt`；子代理读取文件后历史仍保留该消息。
- 父未加载 `RCC.md`（文件不存在或 `RCC_NO_RCC=1`）时，子请求与 0.3.56 完全一致：只有 `prompt` 一条用户消息，无系统消息。
- 子注册表仍不注入技能索引、不暴露 `Skill`/写/Shell/递归，`Read`/`Glob`/`Grep` 仍只在父决策为 `Allow` 时可用；父请求内容、审批、审计与 `/usage` 统计不变。
- 全量门禁通过：Rust **159 单测 + 11 离线集成 = 170**、Python **257**（12 个文件）、合计 **427** 项测试；LLVM 行覆盖 **93.47%**（11324/12115）；Release `rcc 0.3.57`（10,795,520 字节 / 10.30 MiB）；第三方许可证清单与链接检查通过。

## 七、已知边界

- 继承的是父在问题开始时加载的 `RCC.md` 文本快照；子代理运行期间磁盘上的 `RCC.md` 变化不会反映到父或子，与父自身的既有语义一致。
- `--trust-rcc` 显式指定的 `RCC.md` 同样继承（父 `instructions` 不区分自动发现与显式指定）；本批未新增只针对子代理的开关。
- 项目偏好是上下文而非权限：`RCC.md` 文本不会扩大子代理的文件快照或工具集，也不能替代 `--rules`；子代理对 `RCC.md` 的遵循程度取决于模型。
- 技能索引、项目 Hooks、MCP、父会话 `Pair`/历史仍不进入子代理；异步/并发/worktree、模型或工具子集选择、结构化返回、输入/输出 token 拆分仍保留在 [OPEN-ITEMS](OPEN-ITEMS.md) 的 SUBAGENT-01。
- Linux/macOS 未在本机重新构建，结论限定为 Windows 11 x86_64 MSVC 本地实测；全部测试使用离线脚本与回环合成服务，未调用真实模型。
