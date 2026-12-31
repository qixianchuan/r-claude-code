# 67 · Hook payload 截断标记（HOOK-02 第三批）

日期：2026-12-31 · 版本：`0.3.24` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **HOOK-02** 剩余项“stdin 超长字段截断无标记”。`clamp` 把 `input`/`outcome`/`answer` 静默截到 1024 字符（环境变量 `RCC_HOOK_PAYLOAD`）或 3800 字符（stdin 事件 JSON）；hook 脚本无法区分“内容本来就这么长”和“被截断了”。本批在截断时保留固定后缀 `…[truncated]`，总长度仍不超过原上限。

## 改前评审

### 范围

- `src/hooks.rs`：
  - 新增 `const TRUNCATED_SUFFIX: &str = "…[truncated]";`（12 字符）。
  - `clamp(text, max_chars)`：先去掉 `\0` 得到字符序列；若长度 ≤ `max_chars` 原样返回；否则取前 `max_chars - TRUNCATED_SUFFIX.chars().count()` 字符并追加后缀，总字符数仍等于 `max_chars`。`max_chars` 小于后缀长度的极端调用方保底不 panic（当前常量 1024/3800 均远大于 12）。
  - `payload_pair` 的 env（1024）与 stdin（3800）共用 `clamp`，因此两处截断都会带标记；未截断时（含恰好等于上限）不追加标记。
- `src/hooks.rs` 单测 `event_payloads_keep_env_bounded_and_stdin_full`：2000 字符 input 的 env 字段仍 1024 字符并断言 `ends_with("…[truncated]")`；5000 个 emoji 的 stdin 字段仍 ≤3800 字符且以标记结尾、序列化 ≤16 KiB；stdin 未超限的 2000 字符仍完整无标记。
- `Cargo.toml` / `Cargo.lock`：`0.3.23` → `0.3.24`。
- 文档：新增设计/复核，同步 `docs/32-hooks-stdin-timeout.md`、README、OPEN-ITEMS、路线图、验收、源码导读与 review 索引。

### 决策

1. **后缀计入上限**：截断后字段总字符数仍为 1024/3800，不突破既有有界承诺；JSON 序列化与 16 KiB stdin 上限不变（emoji 3800 字符 ≈15.2 KB）。
2. **明确后缀 `…[truncated]`**：单字符省略号 + 方括号英文标记，视觉简洁、字符开销固定 12；未截断/恰好等于上限不加标记。
3. **环境变量同步标记**：`RCC_HOOK_PAYLOAD` 同样由 `clamp` 生成，超 1024 也带标记；旧脚本若只按长度判断不受影响（仍 ≤1024）。
4. **不改钩子协议**：stdin JSON 字段名、事件名、输出判定、超时/取消/改写流程均不变。

### 风险

1. **内容变化**：依赖截断后精确字符/原始前缀的 hook 脚本需要适配；被截掉的内容由 `max_chars - 12` 变为 `max_chars - 12` 之后追加，实际保留内容比旧实现少 12 字符。
2. **`\0` 语义**：先过滤 `\0` 再判断长度，若字符串包含大量 `\0` 可能不被截断；与旧实现跳过 `\0` 后 max 计数略有差异，但 NUL 在 prompt/命令中本就被上层拒绝或罕见。
3. **后缀可被真实内容仿冒**：真实内容本身以 `…[truncated]` 结尾时无法与截断区分；仅可读提示，不用于机器判定。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；Rust 单测更新后全部通过（Rust 119 + Python 219 = 338，以实际为准）。
- `coverage.py`、Release 体积与版本 `0.3.24` 实际回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `d648beba`（`0.3.23`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| `clamp` 行为 | 先过滤 `\0`；长度 ≤ `max_chars` 原样返回；超限时保留 `max_chars - 12` 字符并追加 `…[truncated]`（12 字符），总字符数等于 `max_chars`；`max_chars < 12` 时后缀截到 `max_chars` 不 panic |
| 覆盖范围 | `payload_pair` 的 env（1024）与 stdin（3800）共用 `clamp`，超限均带标记；未超限/恰好等于上限不加标记；JSON 结构与 16 KiB 字节上限未变 |
| 协议与流程 | 事件名、字段名、hook 决策、超时/取消/输入改写、退出码均未改；Python hooks 测试全部通过 |
| 测试覆盖 | Rust `event_payloads_keep_env_bounded_and_stdin_full` 断言 env 1024 且带后缀、stdin 2000 字符完整、5000 emoji stdin ≤3800 且带后缀；全量 Rust 119 + Python 219 = **338**（Debug/Release 各 `Ran 219 tests ... OK`） |
| 格式与编译 | `cargo fmt` 已执行；`verify.py` 含 `cargo fmt --check`、clippy `-D warnings`、Debug/Release 全量通过；无新依赖 |
| 覆盖率 | LLVM 行覆盖 **8418/9095 = 92.56%**（`0.3.23` 8409/9086 = 92.55%；+9 行覆盖、未覆盖保持 677；门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.24`；`rcc.exe` **10,714,112 字节（10.22 MB）**（`0.3.23` 10,648,064，+66,048 / +0.62%） |
| 文档同步 | 新增 `docs/65-hooks-truncation-marker.md`；同步 `docs/32-hooks-stdin-timeout.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：截断后实际保留内容少 12 字符；含 NUL 时过滤后判长与旧实现略有差异；后缀可被真实内容仿冒，仅作可读提示。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 219 tests ... OK`（Debug 与 Release 两轮）。
- `coverage.py`：`Coverage gate passed: 8418/9095 lines; required 85.0%`；`TOTAL ... 9095 677 92.56%`。
- `rcc.exe --version`：`rcc 0.3.24`；`Length 10714112`。
