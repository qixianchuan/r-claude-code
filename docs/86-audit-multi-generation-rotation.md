# 86 · 审计日志多代轮转（PERM-03）

日期：2027-01-02 · 版本：`0.3.45` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](OPEN-ITEMS.md)（“多代/压缩轮转”中的多代部分）。本批为 `--rules-audit FILE` 的按大小轮转增加可配置备份代数 `RCC_AUDIT_ROTATE_GENERATIONS`（`1..=16`，缺省 `1`），不引入压缩。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | 既有轮转只保留单备份 `FILE.1` | 第二次轮转先删除旧的 `.1`，更早的审计历史被静默覆盖，排障无法回看多轮记录 |
| 2 | 备份槽位只校验 `.1` | 配置多代后若 `.2..N` 已有符号链接/重解析点或目录，删除或改名可能跟随链接或踩到非普通文件 |
| 3 | 新环境变量若不在联网前校验 | 非法代数（`0`、`17`、非数字）会让问题跑到模型请求之后才失败，违背审计配置失败闭合 |

## 二、行为

1. 新增环境变量 `RCC_AUDIT_ROTATE_GENERATIONS`，取值 `1..=16`，未设置时默认 `1`（与既有单备份行为一致）；其它值（含 `0`、`17`、负数、非数字、空串）返回 `RCC_AUDIT_ROTATE_GENERATIONS must be 1..=16`，由 `check_audit_path` 在联网前拒绝（退出码 2）。只有启用 `--rules-audit FILE` 时才读取该变量。
2. 轮转仍由 `RCC_AUDIT_ROTATE_BYTES`（`1024..=1073741824`）在追加前触发：`max_bytes > 0` 且现有审计文件非空、`len + line.len() > max_bytes` 时，在持有 `<FILE>.lock` 独占锁期间调用 `rotate_audit(path, generations)`。
3. `rotate_audit` 先预校验全部备份槽 `FILE.1..FILE.N`：存在的槽必须是普通文件且非链接/重解析点（`files::linked`），否则返回 `Invalid rules audit backup file`；`NotFound` 跳过；其它元数据错误或删除/改名失败返回 `rotating audit file failed`。校验全部通过后才修改文件。
4. 修改顺序：若 `FILE.N` 存在则删除；随后按 `index = N-1..=1` 逆序把存在的 `FILE.index` 改名为 `FILE.(index+1)`（缺失的中间槽跳过）；最后把当前 `FILE` 改名为 `FILE.1`，再由 `append_audit_line` 新建 `FILE` 追加本次记录。
5. `generations = 1` 时只保留 `FILE.1`：删除旧 `.1` 后把当前文件改名为 `.1`，与 `0.3.44` 行为相同。超过 N 代的旧备份在轮转时被删除，不保留、不压缩。
6. 轮转错误沿既有路径传播：预检阶段写失败仍返回 `Tool denied: permission audit failed (...)` 并阻止工具执行；结果阶段写失败仍只向 stderr 告警 `Permission audit result failed`，不改变工具结果。
7. 既有审计 schema、锁语义、`RCC_AUDIT_ROTATE_BYTES` 解析与单行超阈值行为不变；审计未开启时仍不创建锁文件或备份。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo test --locked` | 140 个单测 + 11 个离线集成全部通过（0.3.44 为 139 + 11） |
| `python scripts/verify.py` | Python 12 个文件 241 项（`rules` 18，较 0.3.44 的 240 增加 1 条 e2e）；Debug 与 Release 两轮均 `Ran 241 tests ... OK`（29.780s / 30.559s） |
| `python scripts/coverage.py` | 门禁通过：`10110/10867 lines; required 85.0%`（93.03%；0.3.44 为 10055/10811 = 93.01%） |
| Release | `rcc --version` 输出 `rcc 0.3.45`；`target/release/rcc.exe` 10,797,056 字节（10.30 MiB） |
| e2e `tests/rules.py::test_rules_audit_multi_generation_rotation` | 预置 `audit.jsonl` 为 `current-line\n` ×120、`.1`=`one\n`、`.2`=`two\n`；`RCC_AUDIT_ROTATE_BYTES=1024`、`RCC_AUDIT_ROTATE_GENERATIONS=3` 跑一次 `Read ok.txt` 退出码 0，`.1`=`current-line...`、`.2`=`one\n`、`.3`=`two\n`，新 `audit.jsonl` 为 precheck/result 两行且 target 为 `ok.txt`；随后对 `0`/`17`/`x` 各运行一次，均退出码 2、stderr 含 `RCC_AUDIT_ROTATE_GENERATIONS`、零模型请求且 `fresh-*.jsonl` 未创建 |
| Rust 单测 `rotate_audit_keeps_requested_generations_and_rejects_non_files` | `audit`=`current\n`、`.1`=`one\n`、`.2`=`two\n`，`rotate_audit(&audit, 3)` 后 `audit` 不存在，`.1`/`.2`/`.3` 依次为 `current`/`one`/`two`；写入 `fresh\n` 并把 `.2` 换成目录后返回 `Invalid rules audit backup file`，且 `audit`/`.1`/`.3` 内容不变 |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.45`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined |

## 四、为什么不是别的做法

- **新增独立环境变量而不是改 `RCC_AUDIT_ROTATE_BYTES` 的语法**：既有字节阈值保持原样，默认代数 `1` 让旧脚本零改动；用新变量显式表达备份数量，解析简单且失败闭合。
- **上限设为 16 而不是无限**：审计日志每代都是完整文件，代数必须有界；超过 16 直接拒绝而不是静默截断，配置错误在联网前暴露。
- **轮转前预校验全部槽位**：先检查 `.1..N` 再删除/改名，任何槽位是链接/目录时整次轮转失败且既有审计文件与备份保持原样，避免轮转做到一半留下不一致状态，也延续审计路径拒绝链接的安全取向。
- **只做 rename/remove、不复制不压缩**：同目录改名是 O(1) 操作且保留原字节；引入压缩会新增依赖、改变备份文件可读格式，并把“压缩轮转”从 OPEN-ITEMS 剩余项中悄悄改变语义，因此本批只关闭多代部分。
- **不新增锁**：轮转继续在既有 `<FILE>.lock` 独占锁内完成，预检与结果审计共用同一锁机制，不引入第二个锁文件或跨进程序列化新协议。
- **保持单备份默认路径**：`generations=1` 的删除旧 `.1` + 改名路径与旧实现等价，降低回归面。
- **错误文案沿用既有两种**：`Invalid rules audit backup file` 与 `rotating audit file failed` 已被既有调用方和测试识别；仅新增环境变量的错误文案。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/permissions.rs:525` | `fn audit_generations() -> Result<usize, &'static str>`：解析 `RCC_AUDIT_ROTATE_GENERATIONS`，`1..=16`，`NotPresent` 返回 `Ok(1)`，其它错误值返回 `RCC_AUDIT_ROTATE_GENERATIONS must be 1..=16` |
| `src/permissions.rs:539` | `fn rotate_audit(path: &Path, generations: usize) -> Result<(), &'static str>`：构造 `.1..N` 备份路径，全部槽预校验，删除 `.N`，逆序 rename，最后 `path → .1` |
| `src/permissions.rs:569` | `pub fn check_audit_path(path: &Path)`：`audit_max_bytes()?` 后调用 `audit_generations()?`（:571），实现联网前校验 |
| `src/permissions.rs:591` | `fn append_audit_line(..., write_error)`：取得 `generations`（:597），轮转条件命中时调用 `rotate_audit(path, generations)?`（:612） |
| `src/main.rs:455` | `--rules-audit` 帮助文本：补充 `RCC_AUDIT_ROTATE_GENERATIONS=1..=16` 与 `FILE.1..FILE.N` 说明 |
| `tests/rules.py:435` | e2e `test_rules_audit_multi_generation_rotation`：三代轮转 + `.1`/`.2`/`.3` 内容 + 非法值 `0`/`17`/`x` 零请求失败闭合 |
| `src/permissions.rs:2191` | 单测 `rotate_audit_keeps_requested_generations_and_rejects_non_files`：三代偏移、目录槽位拒绝且不破坏已有备份 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；单测 140、离线集成 11。
- `python scripts/verify.py` 退出 0：Python 全部 12 个文件 241 项，Debug 与 Release 两轮均通过。
- `python scripts/coverage.py` 通过门禁（85%），本批结果为 10110/10867 = 93.03%。
- 未设置或设为 `1` 时保持单备份 `.1`；设为 `N`（2..=16）时轮转后保留 `FILE.1..FILE.N` 且内容按新旧顺序偏移；超过 N 的最旧备份被删除。
- 非法代数 `0`、`17`、`x` 在 `check_audit_path` 阶段退出码 2、stderr 含 `RCC_AUDIT_ROTATE_GENERATIONS`、零模型请求且不创建新审计文件/锁文件。
- 任一备份槽为符号链接/目录/非普通文件时返回 `Invalid rules audit backup file`，审计文件与其它合法备份不被删除或改名。

## 七、已知边界

- 只实现多代轮转，不做压缩归档；超过配置代数的最旧备份在下次轮转时删除，不能恢复。
- 轮转仍依赖既有 `RCC_AUDIT_ROTATE_BYTES` 阈值触发；未设置字节阈值时即使设置了代数也不轮转。
- 预校验与删除/改名之间，外部非协作进程仍可能替换备份槽；`<FILE>.lock` 只协调 RCC 进程，不约束外部写入。
- 轮转只做 `remove_file`/`rename`，不额外同步目录或文件；真实断电下的目录项持久性未验证（与既有审计语义一致）。
- 多代会增加磁盘占用（最多约 N 份完整审计文件），没有总字节上限或自动清理；单行超阈值且文件为空时不轮转的既有边界保留。
- 实测仅在 Windows 11 x86_64 MSVC 完成；Unix 依赖同一份 Rust 单元与跨平台 Python 套件（本机未原生运行）。
