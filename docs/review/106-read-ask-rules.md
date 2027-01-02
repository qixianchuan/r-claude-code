# 106 · Read 规则的 ask 审批复核

日期：2027-01-02 · 版本：`0.3.60` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md) · 设计稿：[101 · Read 规则的 ask 审批](../101-read-ask-rules.md)

## 一、范围

- 目标：把规则文件的 `ask` 扩展到 `Read`——命中时在读取前打印 `READ <path>` 并六位确认，支持 `!` 的精确调用记忆；拒绝返回 `Declined` 且不读；`Glob`/`Grep`/`Skill` 仍拒绝 `ask`；其它工具、审批记忆、审计格式、Hooks 与子代理不变。
- 基线：`master` `7e85cde`（`0.3.59`）；开发分支 `feat/0.3.60`。
- 生产改动：`src/permissions.rs`（`parse_source` 的 `ask` 校验）、`src/tools.rs`（`confirm_read`、`read_batch` 两遍流程）、`src/main.rs`（`USAGE` 一行）。
- 测试改动：`src/permissions.rs` 与 `src/tools.rs` 各新增 1 个单测；`tests/rules.py` 新增 helper `read_ask_run` 与 2 个 e2e，非法规则用例的 `ask` 样本改为 `Glob`。
- 文档改动：新增 `docs/101-read-ask-rules.md` 与本复核；同步 `docs/29`、`docs/30`、`docs/88`、`docs/OPEN-ITEMS.md`、`docs/README.md`、`docs/review/00-index.md`、`docs/03-acceptance.md`、`README.md`、`README.en.md`。
- 本批规模：Rust 单测 161 → **163**（+2）+ 离线集成 11，Python 260 → **262**（+2，12 个文件），合计 432 → **436**。

## 二、修前失败样本

在 `0.3.60` 代码合入前，用 `0.3.59` 基线 `7e85cde` 创建干净的分离工作树与独立 `CARGO_TARGET_DIR` 构建 debug `rcc`，在主工作树以该二进制运行新增 e2e `Rules.test_read_ask_rules_confirm_before_reading_and_remember_the_call`：

- 修前 0.3.59 基线 `7e85cde`：`Ran 1 test in 2.446s`、`FAILED (failures=1)`、`AssertionError: False is not true : b'Ask is only supported for Edit, Write, Shell, Mcp and Subagent rules\n'`（`tests/rules.py:488`）。基线在加载规则时拒绝 `Read` 的 `ask`，联网前退出码 2，确认从未出现。
- 修后 0.3.60：`a.txt` 直接读出、`.env` 一次确认后两次读出（第二次走记忆），审计 `approval` 为 `auto`/`confirm`/`remembered`；`tests/rules.py` 4 项 OK。

## 三、风险与决策

1. **敏感文件离“放行”只有一次按键**：`ask` 不改变任何默认行为，只有用户在规则里显式写出才会询问；`deny` 仍优先，CLI 下限不变。相比只靠 `deny`（模型完全看不到文件），`ask` 把“这次能不能读”交给用户，更适合 `.env` 这类有时需要读的文件。
2. **审计保真缺陷（e2e 发现）**：整组预检会把同批后出现的同键调用提前记成 `confirm`，而它实际走了记忆。决策是把 `Ask` 调用的 precheck 延后到确认循环内（仍先于任何执行），非 `Ask` 调用保持整组预检；e2e 以 `['auto','confirm','remembered']` 钉死。
3. **并行批与阻塞确认的冲突**：确认必须发生在任何 `invoke` 之前；按调用顺序串行确认，一次取消即取消本组其余调用；确认通过的调用才一起并行执行。读取本身、取消传播与 `Worker failed` 路径未改动。
4. **记忆被放宽**：记忆键是精确调用（`Read` + `file_path`），只在当前问题内，不越过 Deny/CLI 下限/连续拒绝/审计写失败；`Once` 不记忆；单测断言 `readonly_child()` 不继承记忆。
5. **`Glob`/`Grep` 继续排除**：它们的目标是候选集合，调用级 `ask` 没有稳定语义；`deny` 传播已覆盖“看不见”的场景。
6. **非 TTY 确认路径**：确认复用 `approval::confirm`，测试进程没有 TTY 时读 stdin，输入非 token 即 `Declined`——单测借此断言“未确认不读”，e2e 用 Popen 驱动 token 与 `!`。
7. **非法规则用例的样本更换**：`Read` 的 `ask` 已合法，`test_invalid_and_duplicate_rules_fail_before_network` 改用 `Glob *` 验证 `Ask is only supported` 仍然闭合。

## 四、实现期修正

- **`parse_source` 漏改**：首版只改了错误文案，`matches!` 仍不含 `Kind::Read`，permissions 单测在 `rules()` helper 处 panic；补上后通过。
- **`--allow-read` 每个开关只收一个文件**：tools 单测首版把两个文件写在一个开关后得到 `USAGE` 错误，改为重复 `--allow-read a.txt --allow-read .env`。
- **`invoke` 内的二次 Ask 守卫**：首版在 `invoke` 里再次检查 `Ask` 并返回 `Requires approval`，导致已记忆的读仍失败；`invoke` 只会在 `read_batch` 确认之后到达，删除该守卫。
- **合成批次的 `index`/`id`**：同一批多个 Read 调用需要不同的顶层 `index`（流解析按 index 合并参数）与唯一 `id`（`lib.rs` 校验），否则 `ProtocolError`；只读批的审计是先全部 precheck 再全部 result，结果记录从 `records[3:]` 取。
- **审计保真**：见三.2；调试脚本已删除。

## 五、结果

| 检查 | 结果 |
|---|---|
| `cargo fmt --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| `cargo test --locked` | 通过：163 单测 + 11 离线集成 = **174**（0.3.59 为 161 + 11 = 172；新增 permissions 与 tools 各 1 个单测） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug `Ran 262 tests in 36.824s`、Release `Ran 262 tests in 36.209s`，均 OK（12 个文件） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 11719/12519 = 93.61（门限 85%；0.3.59 为 11603/12396 = 93.60%），coverage 轮 Python `Ran 262 tests in 43.318s` OK |
| Release 构建 | `cargo build --release --offline --locked` 通过；`rcc --version` 输出 `rcc 0.3.60`；`target/release/rcc.exe` 10,832,896 字节（10.33 MiB；0.3.59 为 10,872,832 字节 / 10.37 MiB） |
| `python scripts/third_party.py --check` | 通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses |
| 链接检查 | checked 1655 local links/anchors in 214 files; broken: 0（`python check_links.py .`） |
| 修前失败样本 | `0.3.59` 基线 `7e85cde` 分离工作树运行新 e2e：`Ran 1 test in 2.446s`、`FAILED (failures=1)`、`AssertionError: False is not true : b'Ask is only supported for Edit, Write, Shell, Mcp and Subagent rules\n'`（`tests/rules.py:488`）；修后通过 |
| 定向用例 | `cargo test --locked read_ask` 2 项；`python tests/rules.py` 4 项 `Ran 4 tests in 2.934s` OK |
| 本批测试账 | Rust 163 + 11 + Python 262 = **436**（0.3.59 为 432） |

## 六、未实测与边界

- 确认是阻塞的、按调用顺序串行，非 TTY 下读 stdin token；预览只有转义路径，不显示内容。
- 记忆按精确调用键、仅在当前问题内；同文件不同写法是另一次调用。
- 子代理内的 `Read` `ask` 确认路径未单独实测（只读子注册表保留目标规则，逻辑上同样确认）。
- `Glob`/`Grep`/`Skill` 继续拒绝 `ask`。未用真实模型验证；全部端到端使用回环合成模型服务。Linux/macOS 未在本地复跑，结论限定为 Windows 11 x86_64 MSVC 本地实测。
