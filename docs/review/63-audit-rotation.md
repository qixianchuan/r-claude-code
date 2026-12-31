# 63 · 审计文件跨进程锁与按大小轮转（PERM-03 第四批）

日期：2026-12-31 · 版本：`0.3.20` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **PERM-03** 剩余项“审计轮转/跨进程锁”。当前 `append_audit` / `append_result_audit` 直接 `OpenOptions::append` 写 JSONL：多进程同时写可能交错，长会话审计文件无上限增长。本批加 `<audit>.lock` 侧车文件锁，并支持通过 `RCC_AUDIT_ROTATE_BYTES` 在追加前按大小轮转到 `<audit>.1`（单备份）。

## 改前评审

### 范围

- `src/permissions.rs`：
  - 新增 `RCC_AUDIT_ROTATE_BYTES` 读取与校验：缺省或 `0` 关闭轮转；`1024..=1_073_741_824` 为追加前阈值；其它值返回 `RCC_AUDIT_ROTATE_BYTES must be 0 or 1024..=1073741824`，`check_audit_path` 在联网前返回（退出码 2）。
  - `check_audit_path`：校验环境变量；若 `<audit>.lock` 已存在则拒绝链接/非普通文件（`Invalid rules audit lock file`）；不提前创建锁文件。
  - 抽取 `append_audit_line(path, line, write_error)`：打开/创建 `<audit>.lock` 并 `File::lock()` 阻塞加锁 → 若开启轮转且现有文件非空且 `len + line.len() > max`：校验 `<audit>.1` 非链接/普通文件（存在则删除）→ `rename(path, backup)` → 重新打开/创建 `path` 追加写入 → 关闭。`append_audit` 与 `append_result_audit` 都走此函数，保留原错误文案（`opening audit file failed` / `writing audit record failed` / `writing audit result failed`）。
- `src/main.rs`：`USAGE` 的 `--rules-audit` 说明补充锁/轮转与 `RCC_AUDIT_ROTATE_BYTES` 语义。
- `tests/rules.py`：新增 `test_rules_audit_rotation_and_lock_sidecar`——预置 1080 字节审计文件 + `RCC_AUDIT_ROTATE_BYTES=1024`，断言旧内容完整移入 `audit.jsonl.1`、新审计文件含 precheck/result 两行、`audit.jsonl.lock` 存在；`RCC_AUDIT_ROTATE_BYTES=10` 时联网前退出码 2 且 stderr 含变量名、不发起请求、不创建新审计文件。
- `Cargo.toml` / `Cargo.lock`：`0.3.19` → `0.3.20`。
- 文档：新增设计/复核；同步 README、`docs/35-rules-audit.md`、`docs/56-permission-result-audit.md`、OPEN-ITEMS、路线图、验收与源码导读。

### 决策

1. **默认关闭轮转，显式环境变量开启**：不改变既有审计文件无限追加的默认行为；需要限额的部署设置 `RCC_AUDIT_ROTATE_BYTES`。范围下限 1024 字节避免每行反复轮转，上限 1 GiB 防止误设过大/溢出。
2. **单备份 `.1`**：轮转时旧文件整体重命名为 `<audit>.1`（已存在则先删），只保留一代历史；不做多代/压缩，避免无限备份与额外格式复杂度。
3. **每次追加都加侧车锁**：`File::lock()` 阻塞加锁；预检 record 与结果 record 都串行化，轮转也在锁内完成，避免两进程同时 rename/追加。锁文件 `<audit>.lock` 保留（不删除）避免删除锁文件与持锁者竞态。
4. **轮转失败保持既有闭合语义**：预检阶段返回错误 → `Tool denied: permission audit failed (...)` fail-closed；结果阶段只 stderr 告警不改变 Outcome。
5. **路径安全**：`<audit>.lock` 存在时必须是普通非链接文件；`<audit>.1` 轮转前校验，发现链接/目录则拒绝轮转（返回错误），不删除/重命名目标。

### 风险

1. **单行超过阈值**：空文件时即使一行本身大于阈值也直接写入（不会无限轮转），该文件随后超过阈值；下一次追加会先轮转。文档写明。
2. **锁为阻塞等待**：若另一进程长期持锁，预检会等待（无超时）；符合审计串行化目标，但多进程并发时延迟取决于持锁时间。
3. **锁文件残留与 `.1` 权限**：`.lock` 文件常驻；`.1` 由旧审计文件重命名而来，保留原文件内容与权限；删除旧 `.1` 后不可恢复。
4. **结果记录失败**：若轮转/锁失败发生在结果阶段，仅告警并可能丢失结果记录（与既有结果写失败一致）；预检仍 fail-closed。

### 验收口径

- `cargo fmt --check`、`scripts/verify.py`（Debug/Release）通过；新增轮转/非法开关 Python 测试 + 既有审计测试通过；Rust 119 + Python 218 = **337**（以实际为准）。
- `coverage.py`、Release 体积与版本 `0.3.20` 实际回填；feat + docs 两个英文提交并 push。

## 改后复核

日期：2026-12-31 · 基线 `50ef1897`（`0.3.19`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| 默认行为兼容 | `RCC_AUDIT_ROTATE_BYTES` 未设置或 `0` 时 `audit_max_bytes()=0`，不轮转；`append_audit_line` 仍 `create(true).append(true)` 写 JSONL；既有 4 条记录顺序/字段测试通过 |
| 环境变量校验 | `check_audit_path` 首先校验；仅接受 `0` 或 `1024..=1073741824`；非法值在联网前返回 `RCC_AUDIT_ROTATE_BYTES must be 0 or 1024..=1073741824`；测试断言退出码 2、零请求、不创建审计文件 |
| 轮转逻辑 | 仅当 `max>0 && 现有文件非空 && len + 行长度 > max` 时：校验 `.1` 非链接/普通文件、删除旧 `.1`、`rename(FILE, .1)`、新建 `FILE` 追加；测试预置 1080 字节 + 阈值 1024，断言旧内容完整进入 `.1`，新文件含 precheck/result 两行 |
| 锁与并发 | `<FILE>.lock` 以 `create(true).read(true).write(true).truncate(false)` 打开并 `File::lock()` 阻塞加锁；轮转与追加都在锁内；锁文件常驻不删除；`check_audit_path` 拒绝已存在的链接/目录锁文件。未做多进程争用压力测试，文档如实列为边界 |
| 失败闭合 | `append_audit_line` 返回错误时：预检仍 fail-closed（`Tool denied: permission audit failed (...)`），结果仍仅告警；既有 audit 目录路径失败闭合单测通过 |
| 路径安全 | `.1` 若为链接/目录返回 `Invalid rules audit backup file`，不删除不重命名；锁路径若为链接/目录在启动前拒绝 |
| 编译与格式 | 首次 `verify.py` clippy 报 `OpenOptions::create(true)` 未声明 truncate 行为（`clippy::suspicious-open-options`），补 `.truncate(false)` 后通过；`cargo fmt` 已执行，`verify.py` 含 `cargo fmt --check`、clippy `-D warnings`、Debug/Release 全量 |
| 测试覆盖 | 新增 `test_rules_audit_rotation_and_lock_sidecar` 覆盖有效轮转与非法值；既有审计/规则测试回归通过。Rust 119 + Python 217→218 = **337**（Debug/Release 各 `Ran 218 tests ... OK`，inventory `rules: 11`） |
| 覆盖率 | LLVM 行覆盖 **8348/9021 = 92.54%**（`0.3.19` 8309/8975 = 92.58%；新增 39 行覆盖、7 行未覆盖；门槛 85% 通过） |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.20`；`rcc.exe` **10,765,312 字节（10.27 MB）**（`0.3.19` 10,762,752，+2,560 / +0.02%） |
| 文档同步 | 新增 `docs/61-audit-rotation.md`；同步 `docs/35-rules-audit.md`、`docs/56-permission-result-audit.md`、`docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md` |

### 结论

无阻塞问题，可提交推送。非阻塞观察：单行超阈值时直接写入、仅保留单备份 `.1`、锁阻塞无超时、未做多进程争用压力测试；预检 fail-closed / 结果仅告警的既有语义保持不变。

### 实测输出

- `verify.py`：Rust 108 单测 + 11 离线集成，Python `Ran 218 tests ... OK`（Debug 与 Release 两轮）；Python inventory `rules: 11`、total 218。
- `coverage.py`：`Coverage gate passed: 8348/9021 lines; required 85.0%`；`TOTAL ... 9021 673 92.54%`。
- `rcc.exe --version`：`rcc 0.3.20`；`Length 10765312`。
