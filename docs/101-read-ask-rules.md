# 101 · Read 规则的 ask 审批（PERM-03）

日期：2027-01-02 · 版本：`0.3.60` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](OPEN-ITEMS.md)（“`ask` 仅支持 Edit/Write/Shell/Mcp/Subagent”的剩余边界）。本批把 `ask` 扩展到 `Read`：规则把某个文件的读取判为 `Ask` 时，在读取前打印目标路径并要求六位确认；`--allow-read` / `--share-project` 默认的 `Allow` 行为与输出完全不变，`Glob`/`Grep`/`Skill` 仍不支持 `ask`。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `0.3.59` 的规则解析只允许 `Edit`/`Write`/`Shell`/`Mcp`/`Subagent` 使用 `ask`，`Read` 写 `ask` 在加载时报 `Ask is only supported for Edit, Write, Shell, Mcp and Subagent rules` | 对 `**/.env`、密钥、配置这类“通常可读、但每次读取都该让人看见”的文件，只能整类 `deny`（模型完全看不到）或整类放行（读了也没人知道），没有“逐次确认”的中间档 |
| 2 | `read_batch` 把整组只读调用直接并行执行，没有任何确认路径 | 即使规则判出 `Ask`，也没有代码会在读取前停下来；只读工具是唯一一类完全不经过审批模块的工具 |
| 3 | 文档与 `USAGE` 一直把“`Read`/`Glob`/`Grep`/`Skill` 拒绝 `ask`”列为已知边界 | 用户要让 `.env` 之类的文件“可读但需确认”时没有声明式入口，只能在 prompt 里约定 |

## 二、行为

1. **规则解析允许 `Kind::Read` 使用 `ask`**。错误文案改为 `Ask is only supported for Read, Edit, Write, Shell, Mcp and Subagent rules`；`Glob`/`Grep`/`Skill` 写 `ask` 仍在加载时拒绝（联网前退出码 2）。`Read` 的目标仍是 `file_path` 原文（glob 匹配，与 `deny` 同口径），规则合并仍为 Deny > Ask > Allow、CLI 授权是硬下限：传了 `--allow-read`/`--share-project` 时，无命中规则或命中 `allow` → `Allow`，命中 `ask` → `Ask`，命中 `deny` → `Deny`；未授权时基础决策为 `Deny`，`ask`/`allow` 不能打开它。
2. **只读批的确认流程**。`read_batch` 仍按每组 4 个调用处理：第一遍只对非 `Ask` 调用做 `precheck`（审计与连续拒绝计数），命中的槽位直接填结果；随后按调用顺序逐个处理尚未填槽的调用——决策为 `Ask` 的调用先 `precheck`，再打印 `READ <path>`（路径经 `edit::visible` 转义）并走六位确认；确认通过的调用才进入并行执行。`Once`（六位码）只放行本次；`<码>!` 把该精确调用（`Read` + `file_path`）记入本问题内的 `allow-always` 记忆，之后同键调用不再询问但仍打印 `READ <path>` 行；输入其它内容视为拒绝，工具结果为 `Declined`，文件不读；Esc/Ctrl-C 取消本组其余尚未执行的调用（结果 `Cancelled`）。新问题、新进程重置记忆；记忆不能越过 Deny、CLI 下限、连续拒绝与审计写失败。
3. **审计口径**。`--rules-audit` 的 precheck 记录 `decision:"ask"`、`approval:"confirm"`/`"remembered"`，result 记录 `status:"ok"`/`"declined"`；`Ask` 调用的 precheck 延后到确认循环内写入，因此 `approval` 反映确认那一刻的记忆状态（同一批里后出现的同键调用在首次 `Always` 之后记 `remembered`，而不是预检时统一记 `confirm`）；precheck 仍先于任何执行。
4. **`USAGE` 与文档**。`--rules` 行改为“Ask adds approval for Edit/Write/Shell/Mcp/Subagent and for Read before the file is read (Glob/Grep/Skill still reject ask)”；README 的规则说明、边界行与 OPEN-ITEMS 同步。
5. **其它工具不变**。`Glob`/`Grep` 规则仍是搜索时按实际候选文件路径过滤（调用级 `explain_call` 返回基础决策，`ask` 没有调用级语义）；`Skill` 仍拒绝 `ask`；`Edit`/`Write`/`Shell`/`Mcp`/`Subagent` 的确认流程、审批记忆、连续拒绝计数、Hooks 与子代理均未改动。本批不新增开关。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` | 通过，无格式差异 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：163 单测 + 11 离线集成 = **174**（0.3.59 为 161 + 11 = 172；新增 2 个单测：permissions `read_ask_rules_decide_calls_and_leave_search_filters_alone`、tools `read_ask_rules_confirm_before_reading_and_remember_exact_calls`） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 262 tests in 36.824s`、Release `Ran 262 tests in 36.209s`，均 OK（12 个文件） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 11719/12519 = 93.61（门限 85%；0.3.59 为 11603/12396 = 93.60%），coverage 轮 Python `Ran 262 tests in 43.318s` OK |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.60`；`target/release/rcc.exe` 10,832,896 字节（10.33 MiB；0.3.59 为 10,872,832 字节 / 10.37 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses（版本头随 0.3.60 重新生成） |
| 链接检查 | checked 1655 local links/anchors in 214 files; broken: 0（`python check_links.py .`） |
| 定向用例 | `cargo test --locked read_ask` 2 项；`python tests/rules.py` 4 项（新增 `test_read_ask_rules_confirm_before_reading_and_remember_the_call`、`test_read_ask_rules_once_prompts_again_and_decline_skips_the_file`，以及改动过的非法规则用例与既有 allow-always 用例）`Ran 4 tests in 2.934s` OK |
| 修前失败样本 | `0.3.59` 基线 `7e85cde` 分离工作树运行新 e2e：`Ran 1 test in 2.446s`、`FAILED (failures=1)`、`AssertionError: False is not true : b'Ask is only supported for Edit, Write, Shell, Mcp and Subagent rules\n'`（`tests/rules.py:488`，基线在加载规则时拒绝 `Read` 的 `ask`、联网前退出码 2）；修后通过 |

## 四、为什么不是别的做法

- **只扩到 `Read`，不扩到 `Glob`/`Grep`**：搜索工具的规则是“按实际候选文件路径过滤”，一次调用的目标是一个候选集合而不是单个路径，调用级 `ask` 没有稳定语义；需要“看不见”的场景已有 `deny` 传播（`0.3.25`），而“看见但读之前要确认”正好由 `Read` 的 `ask` 承担。
- **`ask` 而不是只靠 `deny`**：`deny` 让模型完全不知道文件存在，对 `.env` 这类“必要时可以读、但每次都该让人知道”的文件过严；`ask` 把决定权留给用户，`deny` 仍然优先。
- **确认放在并行执行之前、按调用顺序串行**：只读批是 4 个一组的并行执行，读取前确认必须发生在任何 `invoke` 之前；串行保证提示顺序与模型发出的调用顺序一致，一次取消即取消本组其余调用，与 Shell/Edit 的取消语义一致。
- **`Ask` 调用的 precheck 延后到确认循环**：e2e 发现整组预检会把同批后出现的同键调用提前记成 `confirm`，而它实际走了记忆（`remembered`）；延后只影响 `Ask` 调用，非 `Ask` 调用仍在执行前整组预检。
- **沿用既有六位确认而不是新 UI**：确认走 `approval::confirm` / `editor::confirm`（非 TTY 读 stdin、TTY 走编辑器），与 Shell/Edit/Mcp/Subagent 同一套代码与 `!` 记忆规则；不新增 TUI 分支。
- **不新增 CLI 开关**：规则文件是显式可信输入，`ask` 由用户在规则里声明；`--allow-read` 本身仍是“读不询问”的授权，未被改变。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/permissions.rs` | `parse_source` 的 `ask` 校验加入 `Kind::Read`，错误文案更新；新增单测 `read_ask_rules_decide_calls_and_leave_search_filters_alone`（`Read` 规则 `**/.env` ask + `secret.txt` deny：`.env`/`sub/.env` → `Ask`、`secret.txt` → `Deny`、`a.txt` → `Allow`；`Glob`/`Grep`/`Skill` 的 `ask` 仍报错） |
| `src/tools.rs` | 新增 `fn confirm_read(&self, call)`（打印 `READ <visible>`，标签 `read:{path}`，走 `approve_or_remember`）；`read_batch` 第一遍只预检非 `Ask` 调用，`Ask` 调用在确认循环内先 `precheck` 再 `confirm_read`，通过后才进入并行执行；新增单测 `read_ask_rules_confirm_before_reading_and_remember_exact_calls` |
| `src/main.rs` | `USAGE` 的 `--rules` 行同步 |
| `tests/rules.py` | 新增 helper `read_ask_run`（规则 `Read **/.env ask` + `--rules-audit`，按给定的 stdin 回答驱动确认）与 2 个 e2e；非法规则用例的 `ask` 样本改为 `Glob *`（`Read` 的 `ask` 已合法） |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.59` → `0.3.60` |
| `THIRD-PARTY.md` | 由 `python scripts/third_party.py` 重新生成版本头，`--check` 通过 |

## 六、验收条件

- 规则 `{"tool":"Read","match":"**/.env","decision":"ask"}` 在 `--allow-read a.txt --allow-read .env` 下：读 `a.txt` 不询问；读 `.env` 打印 `READ .env` 并要求六位确认，确认后内容原样返回；拒绝时工具结果为 `Declined`、文件不读。
- 确认码后加 `!`：本问题内再次读同一文件不再询问（仍打印 `READ` 行），审计 `approval` 依次为 `confirm`、`remembered`；`Once` 不记忆，再次读同一文件再次询问。
- 同一批里 `a.txt` / `.env` / `.env` 三个调用：只出现一次提示，三个结果按调用顺序返回，审计 precheck 三条 `allow`/`ask`/`ask`、result 三条 `ok`，`approval` 为 `auto`/`confirm`/`remembered`。
- `Glob`/`Grep`/`Skill` 规则写 `ask` 仍在联网前退出码 2；Deny > Ask > Allow 与 CLI 硬下限不变；`--allow-read`/`--share-project` 默认行为与输出与 `0.3.59` 逐字节一致。
- 全量门禁通过：Rust 163 + 11 + Python 262 = **436**；LLVM 行覆盖 93.61（11719/12519）；Release `rcc 0.3.60`；第三方许可证清单与链接检查通过。

## 七、已知边界

- `Glob`/`Grep`/`Skill` 继续拒绝 `ask`；搜索工具只按候选文件路径过滤（Deny 隐藏 / Allow 白名单），没有调用级确认。
- 确认是阻塞的：提示顺序即调用顺序，确认期间同组其它调用等待；非 TTY 下从 stdin 读 token（与 Shell/Edit 相同），没有专门的 TUI；预览只有转义后的路径，不显示文件内容。
- 审批记忆按精确调用键（`Read` + `file_path` 原文）：同文件不同写法（相对/绝对、分隔符）是另一次调用；记忆只在当前问题内，不落盘，不能越过 Deny、CLI 下限、连续拒绝与审计写失败。
- 子代理的只读子注册表保留 `Read` 目标规则（含 `ask`），因此子代理内读命中 `ask` 的文件同样会在读取前确认（同一进程、同一 stdin）；本批未单独实测子代理内的确认路径。
- Linux/macOS 未在本机重新构建，结论限定为 Windows 11 x86_64 MSVC 本地实测；全部测试使用离线脚本与回环合成服务，未调用真实模型。
