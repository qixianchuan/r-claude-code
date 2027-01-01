# 94 · F2 粘贴超限整笔回滚复核

日期：2027-01-02 · 版本：`0.3.48` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · TERM-01](../OPEN-ITEMS.md)；设计稿：[89 · F2 粘贴模式的超限整笔回滚](../89-f2-paste-overflow.md)。

## 一、范围

- 实现：仅 `src/editor.rs` 的 `Buffer` 状态机——新增 `paste_base` 字段，`insert` 增加溢出早退与 F2 超限回滚，F2 开关保存/清空快照；测试也在 `src/editor.rs` 的 `editor::tests` 内。
- 范围边界：只影响增强终端的 F2 粘贴模式超限行为；非 F2 括号粘贴、64 KiB 上限、普通逐行输入、审批与原始模式守卫、输出格式均不变。
- 测试：新增 2 个 Rust 单测 `paste_mode_overflow_restores_pre_paste_text`、`paste_mode_overflow_discards_edits_and_atomic_paste_alike`；未新增或修改 Python 用例，因此 Python 总数保持 243。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.48`；`THIRD-PARTY.md` 头行重新生成；分支 `feat/0.3.48`，基线 `49d2985`（`0.3.47`）。

## 二、修前失败样本

- `0.3.47` 的 `Buffer::insert` 在超限时只执行 `self.overflow = true; return;`，不保存也不恢复进入 F2 前的文本。按旧代码推演新单测 `paste_mode_overflow_restores_pre_paste_text`：`draft`（5 字节）后逐键追加 `蓝`（3 字节），最多可容纳 21843 个 `蓝`（共 5 + 65529 = 65534 字节）；第 21844 个 `蓝` 使总长 65537 > 65536，触发 `overflow` 并只丢弃这一个字。循环结束后 `text` 为 `draft` 加 21843 个 `蓝`，而新测试期望 `text == "draft"`，因此会在该断言失败。旧实现随后按 Enter 清提示、再退出 F2 按 Enter，提交的是这段被截断的长前缀。
- 新单测 `paste_mode_overflow_discards_edits_and_atomic_paste_alike`：`0.3.47` 在 `draft` → F2 → `typed` 后收到 22000 个 `蓝` 的 `Event::Paste`，只丢弃该粘贴块并置 `overflow`，`text` 仍是 `drafttyped`；新测试期望 `draft`，旧实现会在该断言失败。
- 以上修前失败由 `0.3.47`（`49d2985`）代码路径对照推演，未单独重建旧版本二进制复跑；新行为的两条单测均已在 `0.3.48` 通过。

## 三、风险与决策

1. 事务边界：以“进入 F2 到退出 F2（或下一次切换）”为一笔粘贴事务，入口快照原文；回滚目标是进入前的草稿，而不是当前文本的某个前缀，彻底避免截断内容被提交。
2. 溢出状态必须吸收后续插入：`insert` 顶部先判 `self.overflow`，否则恢复后的草稿会在循环后续按键中再次累积，重复溢出并留下非预期后缀；早退也让“溢出等待确认”具有稳定的缓冲内容。
3. 不改变 Enter 语义：`Key::Enter if self.overflow` 仍是先清提示返回 `Continue`；F2 内下一次 Enter 仍插入换行，退出 F2 后 Enter 才提交。这样既保持既有普通超限交互，也让用户先确认提示，不会一按 Enter 就提交回滚后的草稿。
4. 不改变非 F2 括号粘贴：它本来就在单次 `Event::Paste` 内整块超限并保留草稿，`oversized_paste_keeps_draft` 继续锁定；本批只补 F2 逐键路径的事务语义。
5. 不改变 64 KiB 上限与现有渲染/提示：仍是 `self.text.len() + s.len() > 65536` 的字节判断，不调整限制、不改变溢出提示方式、不新增命令或配置。
6. 测试精确覆盖边界：第一个单测用 22000 个 `蓝`（66000 字节）跨过上限，并验证溢出后 Enter 只清提示、退出 F2 后提交文本未变；第二个单测把进入 F2 后的手工输入与一次超限 `Event::Paste` 放在同一事务内，断言两者一并丢弃。
7. 不新增 Python/PTY e2e：该批只涉及 `Buffer` 的同步状态机，单测可完整驱动；真实终端的 F2 事件注入仍属 TERM-01 实机复核范围，避免为状态机改动增加不稳定的伪终端用例。

## 四、实现期修正

- 首版只加入回滚逻辑、没有在 `insert` 顶部拦截 `overflow`。首次 `cargo test` 中 `paste_mode_overflow_restores_pre_paste_text` 失败：超限恢复到 `draft` 后，循环剩余按键继续执行插入，最终缓冲区变为 `draft` 加若干 `蓝`，与期望的 `draft` 不符。补上 `if self.overflow { return; }` 后通过。
- 同轮 `cargo clippy --locked --all-targets -- -D warnings` 报 `collapsible_if`（`src/editor.rs:143`，回滚条件中 `self.paste` 嵌套 `if`），改写为 `self.paste && let Some(base) = &self.paste_base` 的 let-chain 后通过；没有行为变化。
- 修复后 `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 全绿（144 单测 + 11 离线集成）；`Cargo.toml` / `Cargo.lock` 升至 `0.3.48`，`THIRD-PARTY.md` 以 `python scripts/third_party.py` 重新生成，`--check` 通过。
- 新行为以两个 Rust 单测锁定，没有新增 Python 用例；Python 套件总数保持 243。

## 五、结果

- Rust：144 个单测 + 11 个离线集成 = 155（0.3.47 为 142 + 11 = 153，本批 +2 个单测），`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 243 项（与 0.3.47 相同，无新增/修改用例）；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 243 tests ... OK`（45.203s / 40.628s），`VERIFY_EXIT=0`；`scripts/coverage.py` 再跑一轮 `Ran 243 tests ... OK`（51.571s），`COVERAGE_EXIT=0`。
- 覆盖率：`scripts/coverage.py` 门禁通过，`10297/11059 lines; required 85.0%` = 93.11%（0.3.47 为 10259/11022 = 93.08%）。
- Release：`rcc --version` → `rcc 0.3.48`；`target/release/rcc.exe` 10,856,448 字节（10.35 MiB；0.3.47 为 10,855,936 字节 / 10.35 MiB）。
- 合计测试 398 项（Rust 155 + Python 243）。
- `python scripts/third_party.py --check`：`THIRD-PARTY.md` 头行 `rcc 0.3.48`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses。
- 新单测结果：22000 个 `蓝` 后 `text == "draft"`、`overflow == true`、`paste == true`，第一次 Enter 返回 `Continue` 并清 `overflow`，退出 F2 后 Enter 返回 `Submit` 且 `text` 仍为 `draft`；`draft` → F2 → `insert("typed")` → 超限 `Event::Paste` 后 `text == "draft"`。

## 六、未实测与边界

- 未重建 `0.3.47` 二进制复跑修前失败样本；修前差异依据旧 `insert` 的前缀保留路径推演，新行为的两条单测与既有的 `oversized_paste_keeps_draft` 已在 `0.3.48` 实测。
- 没有新增真实终端/伪终端 F2 注入的 Python e2e；新增回归全部是 `Buffer` 层 Rust 单测，中文输入法、窄屏、跨终端显示仍属 TERM-01 待实机复核项。
- F2 事务内的全部输入（含有意输入的文本、换行、缩进与括号粘贴）在超限时一起回滚；需要保留的内容应在进入 F2 前写好，或在清提示后重新输入。
- 第一次 Enter 只清溢出提示且不换行，F2 保持开启；非 F2 括号粘贴的单块原子拒绝语义不变；64 KiB 字节上限未调整。
- 仅在 Windows 11 x86_64 MSVC 本地实测；其他平台执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
