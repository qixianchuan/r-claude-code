# 83 · 第三方许可全文收录（REL-02 第一批）

日期：2027-01-01 · 版本：`0.3.42` · 平台：Windows 11 x86_64 MSVC（本地实测）

[OPEN-ITEMS](OPEN-ITEMS.md) 的 REL-02 在 `0.3.34` 落地了 `THIRD-PARTY.md` 确定性生成与打包断链校验，但 196 个第三方 crate 里有 3 个在本机 registry 中没有许可文件：`r-efi 7.2.0`（上游发布物与源码提交均不含许可文件）与两个生成型 `winapi-i686/x86_64-pc-windows-gnu 0.4.0`（crates.io 包体只含生成的 FFI 源码）。`scripts/third_party.py` 只能对它们输出「缺失」。本批以 `licenses/` 旁车目录收录这 3 个 crate 的 7 份许可全文，在 `manifest.json` 里锚定来源与 SHA-256，脚本失败闭合地校验旁车并新增 `--check`，`THIRD-PARTY.md` 达到 196/196 全覆盖。

## 一、问题

| # | 现象（`0.3.41`） | 后果 |
|---|---|---|
| 1 | 汇总「缺失 3」：`r-efi 7.2.0` 与 `winapi-i686/x86_64-pc-windows-gnu 0.4.0` 在 registry（解包目录与 `.crate` 包）里都没有 LICENSE/COPYING/NOTICE 类文件 | 声明只有许可表达式没有正文，发布附件不完整 |
| 2 | 生成结果只能人工比对，没有「文档与 `Cargo.lock` 是否同步」的机器检查 | 依赖升降级后忘跑脚本不会被发现 |
| 3 | 补进来的旁车文本自身无校验 | 表达式不符、内容被改、依赖移除后的陈旧条目都会静默进入声明 |

## 二、行为

1. `licenses/` 旁车：每 crate 一个 `<name>-<version>/` 子目录放许可正文（UTF-8、LF），`licenses/manifest.json` 记录每个 crate 的 license 表达式、来源取证说明与 `files`（文件名、SHA-256、normalise 后字节数）。本次收录 3 个 crate 共 7 份文本。
2. `scripts/third_party.py`（158 → 224 行）失败闭合集成：manifest 缺失、旁车表达式与 `Cargo.toml` 声明不一致、旁车文件缺失或为符号链接、SHA-256/字节数与 manifest 不符、`Cargo.lock` 不再覆盖的陈旧旁车条目——一律 `SystemExit` 拒绝生成；汇总新增「旁车收录」行，明细表后新增「## 旁车收录」节；`--check` 复用生成路径与盘上 `THIRD-PARTY.md` 比对，不一致即失败并提示重新生成。
3. `THIRD-PARTY.md` 重生成：196 crates / 196 with text / 0 without text / 113 正文块（旁车文本与既有正文块按 normalise 后 SHA-256 去重）/ 0 undetermined；头行版本随 `Cargo.toml` 升到 `0.3.42`。

## 三、实测事实

| 项 | 结果 |
|---|---|
| 探针（一次性脚本扫 `Cargo.lock` 197 包） | 第三方 196 个，仅上述 3 个 crate 缺许可文件；license 字段缺失为 0 |
| winapi 文本来源 | `retep998/winapi-rs` master raw：`LICENSE-MIT` 1073 B（`ce7bc349…`）、`LICENSE-APACHE` 11357 B（`b40930bb…`），与本地 registry `winapi-0.3.9` 所附文件逐字节一致 |
| r-efi 文本来源 | 上游发布物与 commit `c0371abf…` 均无许可文件；MIT / Apache-2.0 取 SPDX license-list-data canonical（1078 B `b05785f9…` / 10280 B `074e6e32…`），LGPL-2.1 取 gnu.org（26419 B `20e50fe7…`） |
| 重生成 + `--check` | `196 crates, 196 with text, 0 without text, 113 text blocks, 0 undetermined`，`THIRD-PARTY.md check OK` |
| 新旧对比 | 7043 → 7581 行；已收录 193 → 196、缺失 3 → 0、正文块 111 → 113（7 份旁车文本按内容去重后仅新增 2 个正文块） |
| 门禁 | Rust 135 单测 + 11 离线集成、Python 237 × 2 轮、LLVM 行覆盖 9779/10536 = 92.82%（`src/` 与测试未动，与 `0.3.41` 相同）；Release `rcc 0.3.42` 10,833,920 字节（与 `0.3.41` 相同） |

## 四、为什么不是别的做法

- **`cargo-about`**：引入新工具链与模板管理，对缺失文本同样要人工补来源；收益只有模板渲染，成本是构建期依赖。
- **把全文内嵌进脚本**：约 60 KiB 文本让脚本不可维护；旁车目录 + manifest 让来源与哈希可审查。
- **只在 README 注明「部分缺失」**：REL-02 的关闭条件就是「各 crate 许可全文」，声明必须自洽。
- **`--check` 单独实现一遍校验**：复用生成路径直接与盘上文件比对，避免两套逻辑漂移。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `licenses/<crate>-<version>/` | 3 个 crate 的 7 份许可正文 |
| `licenses/manifest.json` | 表达式 + 来源取证 + `files[{file,sha256,bytes}]` |
| `scripts/third_party.py` | `load_vendored`、主循环旁车分支、陈旧条目校验、「旁车收录」节、`--check` |
| `THIRD-PARTY.md` | 重生成（196/196/113） |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.41` → `0.3.42` |

产品源码（`src/`）与测试套件零改动。

## 六、验收条件

- `THIRD-PARTY.md` 汇总：已收录 196、旁车收录 3、缺失 0、正文块 113；`python scripts/third_party.py --check` 输出 `check OK`。
- 篡改任一旁车文件、改动 manifest 的表达式或哈希、删除仍被 `Cargo.lock` 覆盖的 manifest 条目，生成一律失败（失败闭合）。
- `python scripts/verify.py` 与 `python scripts/coverage.py` 全绿；数字记在[复核](review/87-third-party-license-texts.md)。

## 七、已知边界

- SHA-256 锚定的是取得时点的上游文本；上游随后修改文本不会被发现（依赖升级时同步更新旁车并复核哈希）。
- r-efi 的 LGPL-2.1 正文只是声明收录，不改变 rcc 自身 `MIT OR Apache-2.0`；传递依赖的兼容性讨论不在范围内。
- 代码签名与正式发行附件仍是 REL-02 剩余项。
- `third_party.py` 不进 CI（与打包、真实模型等脚本一致），registry 探测路径只在开发机验证。