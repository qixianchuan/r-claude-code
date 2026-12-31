# 69 · GitHub Actions 跨平台验证基座复核（REL-01 跨平台验证）

日期：2026-12-31 · 版本：`0.3.26` · 平台：Windows x86_64 MSVC（本地）+ GitHub Actions `ubuntu-latest` / `macos-latest`

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **REL-01** 剩余项“Linux / macOS 实测、远程 Gitee CI 结果核对”。当前只有 Windows 本地验收记录，Linux/macOS 分支未实际运行；本批增加 GitHub Actions 矩阵，并根据首次真实运行结果修复跨平台测试辅助函数。

## 改前评审

### 范围

- 新增 `.github/workflows/ci.yml`：`push`/`pull_request` 到 `master` 及 `workflow_dispatch`；`ubuntu-latest`、`macos-latest` 矩阵；`checkout@v4`、`setup-python@v5`（3.12）、`dtolnay/rust-toolchain@stable`（`rustfmt`/`clippy`/`llvm-tools-preview`）；跑 `python scripts/verify.py`，Ubuntu 额外跑 `python scripts/coverage.py`。
- `tests/network.py` 增加 `close_stdin(proc)`；`tests/mcp_stdio.py` 2 处、`tests/shell.py` 6 处把 `proc.stdin.close()` 改为 `mock.close_stdin(proc)`（关闭后置 `proc.stdin = None`）。
- `Cargo.toml` / `Cargo.lock`：`0.3.25` → `0.3.26`。
- 文档：新增设计/复核，同步 README、README.en、OPEN-ITEMS、路线图、验收、源码导读与 review 索引。

### 决策

1. **GitHub Actions 作为 Linux/macOS 实测环境**：仓库公开在 GitHub，runner 可直接提供 Ubuntu 与 macOS；不需要本地额外虚拟机。
2. **CI 复用 `verify.py`/`coverage.py`**：保持本地与 CI 回归口径一致；Ubuntu 额外跑覆盖率，避免重复跑 macOS 覆盖率。
3. **真实模型不进 CI**：`accept_real.py` 缺 key 自动跳过；密钥只存在本机环境变量。PTY、soak、打包、变异脚本也不进 CI，保持 CI 稳定。
4. **测试修复只针对测试辅助函数**：`communicate()` 在 POSIX Python 3.12 会 flush stdin；关闭后把 `Popen.stdin` 置 `None`，不改变产品代码与 Windows 测试语义。

### 风险

1. **首次运行可能暴露 Unix 分支测试差异**：先推 GitHub 触发真实 runner，失败则按日志修复后重推；本地 Windows 无法提前发现。
2. **CI 资源与稳定性**：不引入缓存/上传、不跑真实模型、`fail-fast: false` 保留两个平台结果；`llvm-tools-preview` 只用于 Ubuntu coverage。
3. **误解为“全平台完整验收”**：CI 只覆盖 `verify.py` 与 Linux coverage，不等同于人工桌面终端/ConPTY/长时间 soak/Gitee CI；文档明确列为边界。

### 验收口径

- workflow YAML 触发并实际在 Ubuntu/macOS 成功完成；记录 run id 与结果。
- 本地 `verify.py`/`coverage.py` 通过；指标回填真实值；feat + fix + docs 英文提交并 push（按纪律先 Gitee 后 GitHub）。

## 改后复核

日期：2026-12-31 · 基线 `035284c4`（`0.3.25`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| workflow 触发与矩阵 | `.github/workflows/ci.yml` 在 `master` push 触发；run `52941123764`（`0e1b3950`）实际运行 `verify (ubuntu-latest)` 与 `verify (macos-latest)` |
| 首次失败与根因 | run `52940547091`（`9f6c71a8`）两个平台均成功完成 fmt/clippy/cargo test 与构建，Python 阶段 11 个错误均为 `ValueError: flush of closed file`；根因是测试在 `stdin.close()` 后调用 `communicate()`，POSIX Python 3.12 会再次 flush 已关闭 stdin |
| 修复范围 | `tests/network.py::close_stdin` 关闭后置 `proc.stdin=None`；`mcp_stdio.py` 2 处、`shell.py` 6 处替换；无 `src/` 改动 |
| 第二次运行（Ubuntu） | `verify (ubuntu-latest)` success；`verify.py` 通过（Debug/Release Python 各 `Ran 220 tests`，`OK (skipped=1)`；跳过项为 Windows sharing modes） |
| 第二次运行（macOS） | `verify (macos-latest)` success；`verify.py` 通过（Debug/Release Python 各 `Ran 220 tests`，`OK (skipped=1)`） |
| Linux 覆盖率 | `coverage.py` 步骤 success；`Coverage gate passed: 8417/9095 lines; required 85.0%`；TOTAL 行覆盖 92.55% |
| 本地 Windows 验证 | `verify.py` 通过：Rust 119（108 单测 + 11 离线集成）+ Python 220 = 339；`coverage.py` 通过：**8424/9102 = 92.55%**；Release `rcc 0.3.26` **10,777,600 字节（10.28 MB）**（`0.3.25` 10,777,088，+512 字节） |
| 版本 | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.26` |
| 文档同步 | 新增 `docs/67-github-actions-matrix.md`；同步 `docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md`、`README.en.md` |

### 结论

无阻塞问题，可提交推送。结论只覆盖 `verify.py` 与 Ubuntu coverage；真实 Anthropic 协议、OpenAI 真实验收重跑、Gitee CI 结果核对、PTY/soak/打包/变异与 Windows CI job 仍属后续/边界。

### 实测输出

- 本地 `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 220 tests ... OK`（Debug 与 Release 两轮）；`rcc --version` = `rcc 0.3.26`；`Length 10777600`。
- 本地 `coverage.py`：`Coverage gate passed: 8424/9102 lines; required 85.0%`；`TOTAL 11394 1040 90.87% 759 51 93.28% 9102 678 92.55%`。
- GitHub Actions run `52941123764`：Ubuntu/macOS jobs 均 success；Ubuntu `Coverage gate passed: 8417/9095 lines; required 85.0%`；两平台 `Ran 220 tests` 各两轮，均 `OK (skipped=1)`。
