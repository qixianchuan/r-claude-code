# 67 · GitHub Actions 跨平台验证基座（REL-01 跨平台验证）

日期：2026-12-31 · 版本：`0.3.26` · 平台：Windows x86_64 MSVC（本地）+ GitHub Actions `ubuntu-latest` / `macos-latest`

`REL-01` 剩余项包含 Linux / macOS 实测与 CI 核对；此前 `scripts/verify.py` 只在 Windows x86_64 MSVC 本机跑过，Unix 分支（Shell 进程组、文件锁、路径规则等）只有条件编译，没有实际运行记录。本批不改产品行为，只增加 GitHub Actions 矩阵，并修复首次跨平台运行暴露的测试脚本问题。

## 行为

- 新增 `.github/workflows/ci.yml`：
  - 触发：`push` 到 `master`、`pull_request` 到 `master`、`workflow_dispatch`。
  - 权限：`contents: read`。
  - 矩阵：`ubuntu-latest`、`macos-latest`，`fail-fast: false`。
  - 步骤：`actions/checkout@v4` → `actions/setup-python@v5`（Python 3.12）→ `dtolnay/rust-toolchain@stable`（`rustfmt`、`clippy`、`llvm-tools-preview`）→ `python scripts/verify.py`；仅 Ubuntu 追加 `python scripts/coverage.py`。
- 首次运行（`9f6c71a8`，run `52940547091`）在 Ubuntu 与 macOS 各暴露 11 个相同错误：`ValueError: flush of closed file`，均来自测试脚本在 `proc.stdin.close()` 后调用 `proc.communicate()`；POSIX 上 Python 3.12 `communicate()` 会再次 flush 已关闭 stdin，Windows 路径没有触发。
- 修复（`0e1b3950`）：`tests/network.py` 新增 `close_stdin(proc)`，先关闭再 `proc.stdin = None`，使 `communicate()` 跳过已关闭管道；`tests/mcp_stdio.py` 2 处、`tests/shell.py` 6 处改用该辅助函数。产品代码无改动。
- 权限/审批/模型协议/存储/工具行为均未改变。

## 为什么这样做

- 仓库已公开托管在 GitHub，直接复用 GitHub-hosted runner 即可获得 Linux 与 macOS 的真实环境，不需要本机维护虚拟机或容器。
- 复用现有 `scripts/verify.py` 与 `scripts/coverage.py`，CI 与本地跑同一套命令，不新建第二套回归口径。
- `accept_real.py` 缺 key 会自动跳过，真实密钥不进 CI；PTY/soak/打包/变异脚本也不进 CI，保持 CI 稳定和密钥隔离。
- 不引入 cargo 缓存与产物上传，减少第三方 action 与配置面；矩阵先覆盖 REL-01 真正缺的 Linux/macOS，Windows 继续以本机验收为主。

## 测试与实测

- 本地 Windows（`0.3.26`）：`python scripts/verify.py` 通过，Rust **119（108 单测 + 11 离线集成）+ Python 220 = 339**；`python scripts/coverage.py` 通过，LLVM 行覆盖 **8424/9102 = 92.55%**；Release `rcc.exe` **10,777,600 字节（10.28 MB）**，`rcc --version` = `0.3.26`。
- GitHub Actions run `52941123764`（`0e1b3950`）：
  - `verify (ubuntu-latest)` 成功：`verify.py` 通过（Debug/Release Python 各 `Ran 220 tests`，`OK (skipped=1)`；跳过项为 Windows sharing modes）；`coverage.py` 成功，Linux 行覆盖 **8417/9095 = 92.55%**（门槛 85% 通过）。
  - `verify (macos-latest)` 成功：`verify.py` 通过（Debug/Release Python 各 `Ran 220 tests`，`OK (skipped=1)`）；Linux coverage 步骤按条件跳过。
- 首次失败 run `52940547091`（`9f6c71a8`）保留在 Actions 历史中，作为修复前证据。

## 边界

- 只验证 `verify.py`（fmt、clippy、cargo test、Debug/Release 构建、Python 回归）与 Ubuntu coverage；不跑 `accept_real.py`、`pty_smoke.py`、`soak.py`、打包与变异脚本。
- GitHub-hosted runner 是非交互 CI 环境，不等同于人工桌面终端；Unix Shell 取消测试通过 `SIGINT` 验证进程组清理，不覆盖 Windows ConPTY。
- Windows CI job 尚未加入矩阵，Windows 继续由本机验收；Gitee CI 结果仍未核对（REL-01 剩余）。
- 真实 Anthropic 协议验收仍被外部条件阻塞；HyperAI 新 key 仅验证 OpenAI 协议端点可用（`/v1/messages` 返回 403）。
- **macOS job 可能因 runner 容量被取消，不是测试失败**：文档提交 `73e5cfd`（run `53004100764`）与 `e0ad340`（run `53062650117`）的 `verify (macos-latest)` 排队约 15 分钟后被标记 Cancelled，注解为 `The job was not acquired by Runner of type hosted even after multiple attempts` 与 `Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times`；job 没有 runner、没有任何步骤执行。两次的代码分别与两平台通过的 run `53003345666`、`53061354542` 相同。读到红叉先看 job 的注解与步骤列表：步骤为空且注解如上，选 Re-run failed jobs 重跑即可；有步骤执行且失败才是真实的回归。
