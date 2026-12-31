# 57 · 用户规则禁用开关 `RCC_NO_USER_RULES`（PERM-03 第一批）

日期：2026-12-31 · 版本：`0.3.14` · 平台：Windows x86_64 MSVC

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **PERM-03** 剩余项“用户规则禁用开关”。现有 `~/.rcc/rules.json`（Windows 为 `%LOCALAPPDATA%\.rcc\rules.json`）会被 `Rules::load_user()` 自动读取并合并到 CLI/项目规则；用户无法在不移动/删除规则文件的情况下临时禁用，也无法在脚本/测试中明确验证“无用户规则”配置。本批增加环境变量开关 `RCC_NO_USER_RULES`。

## 改前评审

### 范围

- `src/permissions.rs`：`Rules::load_user()` 读取 `RCC_NO_USER_RULES`：
  - 未设置或 `"0"` → 保持原行为，读取用户规则；
  - `"1"` → 直接返回 `Ok(Rules::default())`，不访问 `~/.rcc`，不因用户规则损坏/超限报错；
  - 其它值 → 返回 `Err("RCC_NO_USER_RULES must be 0 or 1")`，在联网前失败闭合（与 `RCC_NO_RCC` 一致）。
  - `Rules::load_user_from` 不变（供单元测试直接按 home 读取）；CLI/项目规则合并逻辑不变。
- `src/main.rs`：`USAGE` 增加 `RCC_NO_USER_RULES=1` 说明。
- `tests/rules.py`：新增测试验证 `RCC_NO_USER_RULES=1` 跳过用户规则且不要求文件有效，非法值 `2` 在联网前退出码 2。
- `Cargo.toml` / `Cargo.lock`：版本 `0.3.13` → `0.3.14`。
- 文档：新增设计/复核并同步 README、OPEN-ITEMS、33 用户规则等。

### 决策

1. **只禁用用户级规则**：不影响 `--rules FILE`、`--trust-rules DIR`、项目/用户合并；只负责 `Rules::load_user()` 这一路。
2. **`1` 时短路、不读取文件**：即使 `~/.rcc/rules.json` 损坏或 `.rcc` 是非法结构也被跳过；用户显式选择禁用，不因被禁用的源报错。
3. **非法值 fail-closed**：与 `RCC_NO_RCC` 相同，只接受缺省/`0`/`1`；`2`/`true` 等返回静态错误，CLI 在联网前退出码 2。
4. **环境变量每次加载读取**：与 `RCC_NO_RCC` 一致，不缓存；设置只影响当前进程/子进程。

### 风险

1. **安全预期**：禁用用户规则意味着用户级 `deny` 不再保护；这是显式 opt-out，CLI 授权硬下限与 CLI/项目规则仍生效；文档需明确。
2. **测试隔离**：通过 Python 子进程环境变量设置，不污染其他测试；`load_user_from` 单测不受影响。
3. **错误文案**：非法值文案固定，与 `USAGE` 说明同步。

### 验收口径

- 用户规则 deny `secret.txt` 时正常（未设开关）仍拦截；设置 `RCC_NO_USER_RULES=1` 后同一请求不拦截（Read 成功返回内容）。
- 用户规则文件为非法 JSON 且 `RCC_NO_USER_RULES=1`：不因用户规则失败，正常进入模型请求并退出码 0。
- `RCC_NO_USER_RULES=2`：退出码 2，stderr 含 `RCC_NO_USER_RULES must be 0 or 1`，不发模型请求。
- 既有用户规则/项目规则/审计测试全部回归通过。
- `verify.py` Debug/Release、`coverage.py`、版本 `0.3.14`、真实模型未重跑（本机无 key）按实际输出回填；feat + docs 两个英文提交并 push。

## 改后复核

- `src/permissions.rs`：`Rules::load_user()`（229）新增 `RCC_NO_USER_RULES` 校验：未设置/`"0"` 为 false，`"1"` 为 true，其他值返回 `Err("RCC_NO_USER_RULES must be 0 or 1")`；`true` 时直接返回 `Ok(Self::default())`，不访问 `~/.rcc`，不校验/读取用户规则文件；`false` 走原 `user_state_home()` + `load_user_from()`。`load_user_from`、`Rules::parse`、CLI/项目规则合并、`registry()` 中调用点（`Rules::load_user()?`，`repl::start` 同样调用）未改。
- `src/main.rs`：`USAGE`（453）在用户级规则说明后追加 `set RCC_NO_USER_RULES=1 to skip it (0/1; other values rejected before any model request)`。
- **测试与指标**：`python scripts/verify.py` Debug/Release 双通过——Rust **108 单测 + 11 离线集成 = 119**，Python 各 **215（+1，rules 10）**，合计 **334**；`cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/coverage.py` **8216/8870 = 92.63%**（`0.3.13` 为 8209/8863 = 92.62%；`permissions.rs` 1254 行/31 未覆盖=97.53%）；Release `rcc 0.3.14` **10,780,672 字节（10.28 MB）**，较 `0.3.13` 10,727,936 字节 +52,736 字节（+0.49%）。
- **回归明细**：
  - `test_user_rules_disable_switch`（`tests/rules.py`）：用户级规则 deny `secret.txt` 且 `RCC_NO_USER_RULES=1` 时，`--root ... --share-project` 的 Read 工具结果返回 `hidden`（未被用户规则拦截）；把用户规则改成非法 JSON 后仍退出码 0 且发出 1 次模型请求（被禁用源不校验）；设置 `RCC_NO_USER_RULES=2` 时退出码 2、stderr 含 `RCC_NO_USER_RULES must be 0 or 1`、零模型请求。
  - 既有 `test_user_rules_auto_load_and_invalid_fails_before_network`、项目规则/审计/规则文件校验等 rules 测试全部通过。
- **验收对照**：`RCC_NO_USER_RULES=1` 只跳过用户级规则，非法值 fail-closed；`load_user_from` 直接调用路径/单测不受影响；USAGE 文案同步。

## 非阻塞观察

1. **安全语义**：`RCC_NO_USER_RULES=1` 会关闭用户级 `deny`/`ask` 规则，属显式 opt-out；CLI 授权硬下限、CLI `--rules` 与项目 `--trust-rules` 仍生效；若用户误设该环境变量需自行在启动脚本中排查。
2. **读取时机**：环境变量在每次 `Rules::load_user()` 调用时读取（每次 CLI 进程启动一次/交互启动一次），运行中修改父进程环境不会影响已启动进程；子进程/工具命令继承环境变量，可能影响其启动的嵌套 rcc。
3. **大小写/空白**：仅精确接受缺省/`"0"`/`"1"`；`"true"`、带空格等会被拒绝并 fail-closed，与 `RCC_NO_RCC` 一致。
4. **未覆盖**：无跨会话信任持久化、隐式项目规则自动发现、规则命中来源/审批结果/执行结果审计等 PERM-03 其余项仍未实现。

## 结论

**通过，可提交。** `0.3.14` 为 PERM-03 补上用户规则禁用开关 `RCC_NO_USER_RULES`：`1` 跳过 `~/.rcc/rules.json` 且不读取校验，`0`/缺省保持原行为，其它值在联网前 fail-closed；规则合并、CLI/项目规则与 `load_user_from` 均不变。Rust 119（108 单测 + 11 离线集成）+ Python 215 = 334 测试全绿，LLVM 行覆盖 92.63%，版本 `0.3.14` 纯数字递增；显式 opt-out 安全语义与嵌套进程继承列为非阻塞观察。

