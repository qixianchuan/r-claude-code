# 89 · F2 粘贴模式的超限整笔回滚（TERM-01）

日期：2027-01-02 · 版本：`0.3.48` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · TERM-01](OPEN-ITEMS.md)（“F2 模式逐键粘贴可能保留前缀”）。本批在进入 F2 粘贴模式时快照当前草稿；F2 模式内任一插入会使输入超过 64 KiB（UTF-8 字节）时，整笔恢复为进入 F2 前的草稿并忽略后续插入，直到 Enter 清掉溢出提示。非 F2 括号粘贴保持原有原子拒绝与保留草稿行为，64 KiB 上限与既有按键语义不变。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | Windows 的 F2 粘贴模式按逐键输入累积文本（不依赖按键时间猜测粘贴）；`0.3.47` 的 `Buffer::insert` 在 `self.text.len() + s.len() > 65536` 时只置 `overflow = true` 并丢弃当前这一次插入，已经进入 `text` 的前缀原样保留 | 粘贴内容在 64 KiB 边界被静默截断，用户看到的是不完整文本 |
| 2 | 溢出状态下按 Enter 只清掉 `overflow` 并返回 `Continue`；用户随后退出 F2 再按 Enter，或继续输入后再提交，都会把截断后的前缀当作完整输入发送 | 超长提示可能被当作“已确认/已处理”，但实际提交的是残缺内容；大段代码或命令可能因尾部丢失而语义改变 |
| 3 | 非 F2 的单次括号粘贴早已按“超限整块拒绝并保留草稿”处理（`oversized_paste_keeps_draft`），而 F2 的逐键粘贴没有事务边界 | 两条粘贴路径语义不一致：同一份超限内容经括号粘贴不会改变草稿，经 F2 却留下可提交的前缀 |
| 4 | `0.3.47` 没有覆盖 F2 溢出回滚行为的单测 | 前缀残留、溢出后继续插入等回归无法被测试发现 |

## 二、行为

1. `Buffer` 新增 `paste_base: Option<String>`。按 F2 从普通模式进入粘贴模式（`paste` 由假变真）时把当前 `text` 克隆保存到 `paste_base`；再按 F2 退出时清空（`self.paste.then(|| self.text.clone())`）。
2. `Buffer::insert` 顶部先检查 `if self.overflow { return; }`：溢出提示被 Enter 清掉之前，所有插入（普通字符、`Event::Paste`、F2 模式下的 Enter 换行与 Tab 缩进）一律忽略，恢复出的草稿不会再次被填满。
3. F2 模式内任意一次插入若使 `self.text.len() + s.len() > 65536`：置 `self.overflow = true`；存在 `paste_base` 时令 `self.text = base.clone()`、`self.pos = self.text.len()`，把光标放到恢复后草稿末尾，然后返回。该次输入及进入 F2 之后输入的全部内容都被丢弃，不留下截断前缀。
4. 溢出后的第一次 Enter 沿用既有分支 `Key::Enter if self.overflow => self.overflow = false`，只清除提示并返回 `Continue`，不提交也不追加换行。此时 F2 仍处于开启状态、缓冲区仍是进入 F2 前的草稿；下一次 Enter 仍按 F2 语义插入换行。退出 F2 后按 Enter 提交的是这份草稿（单测断言仍等于 `draft`）。
5. 退出 F2 之后，未提交的文本就是进入 F2 前的草稿；F2 期间（含溢出前）的手工输入、换行、缩进以及括号粘贴均属于同一笔事务，不单独保留。清掉溢出提示后可以继续从该草稿编辑或重新粘贴。
6. 非 F2 模式行为不变：超过 64 KiB 的单次括号粘贴仍只拒绝该粘贴块，`overflow` 提示与草稿保留语义照旧；64 KiB 仍是 UTF-8 字节上限，`Demo`/普通逐行输入路径不受影响。
7. 新增两个 `editor::tests` 单测锁定回滚与溢出后忽略插入。不新增配置、环境变量、命令行开关或输出文件。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo test --locked` | 144 个单测 + 11 个离线集成全部通过（0.3.47 为 142 + 11） |
| 单测 `paste_mode_overflow_restores_pre_paste_text` | `draft` → F2 → 逐键 22000 个 `蓝`（每字 3 字节）→ `overflow == true`、`paste == true`、`text == "draft"`；第一次 Enter 返回 `Continue` 并清 `overflow`；退出 F2 后 Enter 返回 `Submit`，`text` 仍为 `draft` |
| 单测 `paste_mode_overflow_discards_edits_and_atomic_paste_alike` | `draft` → F2 → `insert("typed")`（文本为 `drafttyped`）→ `Event::Paste` 22000 个 `蓝` → `overflow == true`、`text == "draft"`、`paste == true` |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 243 项（无新增 Python 用例），Debug 与 Release 两轮均 `Ran 243 tests ... OK`（45.203s / 40.628s） |
| `python scripts/coverage.py` | 门禁通过：`COVERAGE_EXIT=0`，`10297/11059 lines; required 85.0%`（93.11%；0.3.47 为 10259/11022 = 93.08%）；本轮 Python 51.571s |
| Release | `rcc --version` 输出 `rcc 0.3.48`；`target/release/rcc.exe` 10,856,448 字节（10.35 MiB；0.3.47 为 10,855,936 字节） |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.48`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |

## 四、为什么不是别的做法

- **按 F2 模式做事务边界，而不是按每次 `Event::Paste`/每次按键**：Windows 的 F2 路径主要接收逐键 `Key::Char`，单次事件没有“整笔粘贴”的概念；只有 F2 的开/关能稳定界定用户心目中的一笔粘贴。进入时快照、退出时丢弃快照即可覆盖逐键输入和期间发生的括号粘贴。
- **恢复进入 F2 前的草稿，而不是保留已接受的前缀并禁止提交**：前缀本身就是被截断内容的一部分，保留它要么迫使实现另一套“这是截断内容”的状态与确认交互，要么仍可能在用户未注意时被提交；直接回到事务开始前的状态，使超限等价于“这笔粘贴没有发生”，与前缀内容无关。
- **溢出期间在 `insert` 顶部直接忽略，而不是恢复后允许继续填**：恢复草稿后若继续接收按键，草稿会再次累积直到下一次超限，等于把截断问题推迟并重复；忽略到 Enter 确认为止，保证缓冲区在恢复后保持可预测，测试也能断言完整草稿。
- **保留第一次 Enter 只清提示的既有语义**：它避免“刚看到溢出提示就误提交”，并保持普通超限路径的既有交互与测试；F2 仍开启、需要显式退出后再 Enter，是原有按键契约，不引入新键或新的确认码。
- **不改变非 F2 括号粘贴和 64 KiB 上限**：括号粘贴的原子拒绝已被 `oversized_paste_keeps_draft` 锁定；上限是已有的输入安全边界，不是本批要调整的参数。
- **只加 Rust 单测、不新增 PTY e2e**：本批改动全部在 `Buffer` 的状态机内，两个单测直接驱动 `handle`/`insert` 就能精确断言 65536 边界；伪终端里注入 F2 与逐键事件成本高且依赖终端，留作 TERM-01 既有实机复核项。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/editor.rs:118` | `struct Buffer`：新增字段 `paste_base: Option<String>`（`src/editor.rs:122`） |
| `src/editor.rs:138` | `Buffer::insert`：顶部 `if self.overflow { return; }`（`src/editor.rs:139`）；超限块置 `overflow = true`，F2 模式有 `paste_base` 时恢复 `text` 并把 `pos` 放到末尾（`src/editor.rs:142`–`src/editor.rs:152`） |
| `src/editor.rs:189` | `Key::F(2)`：切换 `paste`，开启时以 `self.paste.then(|| self.text.clone())` 保存快照，关闭时清空 |
| `src/editor.rs:193` | `Key::Enter if self.overflow`：仅清 `overflow` 并继续，保持既有溢出确认语义 |
| `src/editor.rs:410` | 单测 `paste_mode_overflow_restores_pre_paste_text`：逐键 22000 个 `蓝` 超限后回滚，第一次 Enter 只清提示，退出 F2 后提交原草稿 |
| `src/editor.rs:428` | 单测 `paste_mode_overflow_discards_edits_and_atomic_paste_alike`：F2 内手工输入后一次超限括号粘贴也回滚到进入 F2 前草稿 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.47` → `0.3.48`；`THIRD-PARTY.md` 头行同步 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；单测 144、离线集成 11。
- `python scripts/verify.py` 退出 0：Python 全部 12 个文件 243 项，Debug 与 Release 两轮均通过。
- `python scripts/coverage.py` 通过门禁（85%），本批结果为 10297/11059 = 93.11%。
- F2 模式进入后取快照；F2 内逐键输入或括号粘贴使总字节超过 65536 时，`text` 恢复为进入前草稿、`pos` 位于末尾、`overflow` 为真；溢出期间后续插入全部被忽略，直到 Enter 清掉提示。
- 溢出后第一次 Enter 不提交、不换行；退出 F2 后按 Enter 才提交，且提交文本仍等于进入 F2 前的草稿。
- 非 F2 的普通超限括号粘贴保持 `oversized_paste_keeps_draft` 的既有语义。
- Release `rcc --version` 为 `rcc 0.3.48`，`THIRD-PARTY.md` 头行已同步且 `--check` 通过。

## 七、已知边界

- 只改动增强终端的 F2 粘贴模式；普通逐行输入、非 F2 括号粘贴、审批读取与原始模式守卫未改。64 KiB 仍是 UTF-8 字节上限，不动态增长。
- F2 内整笔事务都会回滚，包括进入 F2 后有意输入的文字、换行、缩进与期间发生的括号粘贴；需要保留的内容应在进入 F2 前写好，或清掉溢出提示后重新输入。
- 第一次 Enter 只清溢出提示且不追加换行，F2 状态保持不变；这是既有契约，本批没有新增“恢复草稿后自动退出 F2”的行为。
- 新增回归是 `editor::Buffer` 的 Rust 单测；没有在真实终端/伪终端中自动注入 F2 与逐键粘贴的 e2e，中文输入法、窄屏与跨终端显示仍按 TERM-01 等待实机复核。
- 仅在 Windows 11 x86_64 MSVC 本地实测；其他平台执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
