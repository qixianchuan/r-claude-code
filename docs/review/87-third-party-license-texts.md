# 87 · 第三方许可全文收录复核

日期：2027-01-01 · 版本：`0.3.42` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[83 · 第三方许可全文收录](../83-third-party-license-texts.md)、[OPEN-ITEMS · REL-02](../OPEN-ITEMS.md)。

## 一、范围

`licenses/` 旁车（3 个 crate、7 份许可正文 + `manifest.json`）；`scripts/third_party.py` 失败闭合校验与 `--check`（158 → 224 行）；`THIRD-PARTY.md` 重生成；`Cargo.toml` / `Cargo.lock` 版本 `0.3.42`。产品源码（`src/`）与测试套件零改动；既有节顺序不变（仅在明细表后新增「旁车收录」节），正文块编号规则与汇总口径不变。

## 二、修前失败样本

`0.3.41` 上：`THIRD-PARTY.md` 汇总「缺失 3」，`r-efi 7.2.0` 与两个生成型 `winapi-*pc-windows-gnu 0.4.0` 在明细表中没有许可文件与正文编号；不存在 `--check`，依赖变更后忘跑脚本、旁车内容被改、manifest 表达式与 `Cargo.toml` 漂移都不会被发现。修后三项闭合：重生成后缺失 0；`--check` 与盘上文件比对；旁车校验失败一律拒绝生成。

## 三、风险与决策

1. **风险：许可文本来源不可信。** 决策：winapi 取上游仓库 master raw，并与本地 registry `winapi-0.3.9` 所附文件逐字节比对一致；r-efi 上游发布物与源码提交均无许可文件，取 SPDX license-list-data 与 gnu.org 的 canonical 文本；全部 SHA-256 写进 `manifest.json` 取证。
2. **风险：旁车腐化或陈旧。** 决策：失败闭合——manifest 缺失、表达式与 `Cargo.toml` 不一致、文件缺失/符号链接、SHA-256/字节数不符、`Cargo.lock` 不再覆盖的条目，一律 `SystemExit`，绝不静默跳过或代填。
3. **风险：`--check` 与生成逻辑漂移。** 决策：`--check` 复用同一条生成路径，只与盘上文件比对，不单独实现校验。
4. **决策：不做 `cargo-about`。** 引入工具链与模板管理，对缺失文本仍要人工补来源；旁车方案零新依赖。

## 四、实现期修正

- vendor 取证脚本首跑 `TypeError`（程序内拼接路径残行）修复后重跑。
- `third_party.py` 的三次增量补丁尝试均因补丁锚点与文件实际内容不匹配而未落地，改为以读出的 158 行原文为底稿整文件重写（224 行）一次成功；教训是锚点必须逐字核对真实文件行。

## 五、结果

- `python scripts/verify.py`：格式、严格 Clippy、Rust 测试全部通过；Debug 与 Release 两轮 Python 套件各 `Ran 237 tests ... OK`。
- Rust **135 单测** + **11** 离线集成 = **146**；Python **237**，合计 **383**（`src/` 与测试未动，与 `0.3.41` 相同）。
- `python scripts/coverage.py`：LLVM 行覆盖 **9779/10536 = 92.82%**（门禁 85%）。
- `python scripts/third_party.py --check`：**196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined**，`check OK`。
- Release `rcc 0.3.42`，**10,833,920 字节（10.33 MiB）**（与 `0.3.41` 相同）。

## 六、未实测与边界

- SHA-256 锚定取得时点；上游文本后续变更不会被自动发现。
- `third_party.py` 不进 CI；GitHub Actions 上未验证其 registry 探测路径。
- 脚本面向 registry 来源（本仓库 196 个第三方 crate 均如此）；git/path 依赖的探测路径未实测。
- 代码签名与正式发行附件仍开放（REL-02 剩余项）。