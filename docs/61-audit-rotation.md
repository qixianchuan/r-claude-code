# 61 · 审计文件跨进程锁与按大小轮转（PERM-03 第四批）

日期：2026-12-31 · 版本：`0.3.20` · 平台：Windows x86_64 MSVC

`--rules-audit FILE` 的预检/结果记录原先每次直接 `OpenOptions::append` 写入：多进程同时写缺少协调，长会话审计文件也无上限增长。本批为每次追加加 `<FILE>.lock` 侧车文件独占锁，并支持通过 `RCC_AUDIT_ROTATE_BYTES` 在追加前按大小轮转到 `<FILE>.1`（单备份）。

> 后续变更（`0.3.45`）：在单备份基础上新增 `RCC_AUDIT_ROTATE_GENERATIONS=1..=16`（缺省 1）控制保留的备份代数 `FILE.1..FILE.N`，轮转前预校验全部备份槽（链接/目录拒绝且不修改任何文件），删除 `.N` 后逆序改名；非法值联网前退出 2；仍不做压缩。详见 [86 · 审计日志多代轮转](86-audit-multi-generation-rotation.md)。

## 行为

### 环境变量

| 值 | 行为 |
|---|---|
| 未设置 / `0` | 关闭轮转，保持仅追加（默认，兼容旧行为） |
| `1024..=1073741824` | 追加前若现有文件非空且 `len + line.len() > 阈值`，先把 `FILE` 重命名到 `FILE.1`，再新建 `FILE` 追加本行 |
| 其它值（含非数字、负数、越界、空串） | `check_audit_path` 返回 `RCC_AUDIT_ROTATE_BYTES must be 0 or 1024..=1073741824`，联网前退出码 2 |

`--rules-audit` 未使用时完全不读取该变量。

### 追加与锁

`src/permissions.rs`：

- `audit_sibling(path, ".lock"/".1")` 生成侧车路径；`audit_max_bytes()` 解析并校验环境变量。
- `check_audit_path`：先校验环境变量；沿用审计文件链接/非文件拒绝；若 `<FILE>.lock` 已存在且是链接/非普通文件则返回 `Invalid rules audit lock file`；不提前创建锁文件。
- `append_audit_line(path, line, write_error)`：
  1. 打开/创建 `<FILE>.lock`（`create(true).read(true).write(true).truncate(false)`），调用 `File::lock()` 阻塞加锁。
  2. 若开启轮转且现有 `FILE` 非空且 `len + line.len() > max`：校验 `<FILE>.1`（存在则必须是普通非链接文件，删除旧备份后 `rename(FILE, FILE.1)`）；轮转失败返回错误。
  3. 重新以 `create(true).append(true)` 打开 `FILE` 写入本行，关闭文件后释放锁。
- `append_audit` 与 `append_result_audit` 共用 `append_audit_line`，保留既有错误文案（`opening audit file failed` / `writing audit record failed` / `writing audit result failed`）。
- 预检写失败（含锁/轮转失败）仍返回 `Tool denied: permission audit failed (...)` fail-closed；结果写失败仍只 stderr 告警 `Permission audit result failed` 不改变 Outcome。

## 边界

- **单行超阈值**：`FILE` 为空时即使单行本身超过阈值也直接写入（不循环轮转）；此后该文件会超过阈值，直到下一次追加触发轮转。
- **单备份（`0.3.44` 及以前）**：只保留一代 `FILE.1`，再次轮转时旧 `.1` 先被删除。`0.3.45` 起由 `RCC_AUDIT_ROTATE_GENERATIONS=1..=16`（缺省 1）控制代数：保留 `FILE.1..FILE.N`，超过 N 的最旧备份在轮转时删除；仍不做压缩。
- **锁阻塞无超时**：另一进程长期持锁时预检会等待；`.lock` 侧车文件常驻，不随会话删除。
- **仅保护协作进程**：锁只覆盖通过本实现的 RCC 进程；外部程序直接写审计文件不受约束；`.1` 重命名同样只在锁内进行。
- **未做多进程压力测试**：本批以单进程轮转测试 + `File::lock()` 实现为准，未加入并发争用压力用例（沿用“如实记录未测”）；
- 结果阶段锁/轮转失败只告警可能丢结果行，与既有结果写失败边界一致。

## 测试与实测

- `tests/rules.py::test_rules_audit_rotation_and_lock_sidecar`：预置 1080 字节 `audit.jsonl`（`old-line\n * 120`），设 `RCC_AUDIT_ROTATE_BYTES=1024` 跑一次 `Read ok.txt`：`audit.jsonl.1` 内容与旧文件完全一致，新 `audit.jsonl` 含 `precheck`/`result` 两行且 target 为 `ok.txt`，`audit.jsonl.lock` 存在。随后设 `RCC_AUDIT_ROTATE_BYTES=10` 启动新审计文件：退出码 2、stderr 含变量名、零请求、`fresh.jsonl` 未创建。
- 既有审计测试（4 条记录字段、audit 目录路径失败闭合）与规则测试全部回归通过。
- 全量 `python scripts/verify.py`（Debug/Release）通过：Rust **119（108 单测 + 11 离线集成）+ Python 218 = 337**（Python inventory `rules: 11`，total 218）。
- `python scripts/coverage.py`：LLVM 行覆盖 **8348/9021 = 92.54%**（门槛 85% 通过）。
- Release `rcc.exe` **10,765,312 字节（10.27 MB）**，`rcc --version` = `0.3.20`。
- 真实模型未重跑（验收受外部条件阻塞：HTTP 429/403；凭据与采购信息不入库；最近真实通过仍为 `0.3.2` 8/8）。
