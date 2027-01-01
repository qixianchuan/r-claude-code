# 91 · 审计日志多代轮转复核

日期：2027-01-02 · 版本：`0.3.45` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · PERM-03](../OPEN-ITEMS.md)；设计稿：[86 · 审计日志多代轮转](../86-audit-multi-generation-rotation.md)。

## 一、范围

- 实现：`src/permissions.rs` 新增 `audit_generations()` 与 `rotate_audit()`，`check_audit_path` 与 `append_audit_line` 接入；`src/main.rs` 的 `--rules-audit` 帮助文本同步新环境变量。
- 范围边界：仅多代轮转与环境变量校验；既有审计 JSONL schema、`<FILE>.lock` 锁、`RCC_AUDIT_ROTATE_BYTES` 解析、单行超阈值不轮转、预检失败闭合与结果失败告警均不改；不实现压缩。
- 测试：`src/permissions.rs` 新增 1 个单测 `rotate_audit_keeps_requested_generations_and_rejects_non_files`；`tests/rules.py` 新增 e2e `test_rules_audit_multi_generation_rotation`。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.45`；`THIRD-PARTY.md` 头行重新生成；分支 `feat/0.3.45`，基线 `08961ca`（`0.3.44`）。

## 二、修前失败样本

- `0.3.44` 的 `append_audit_line` 只看 `RCC_AUDIT_ROTATE_BYTES`，轮转时只处理 `FILE.1`：存在旧 `.1` 就删除，然后把当前 `FILE` 改名为 `.1`，不会读取任何代数配置，也不会移动 `.2..N`；按本批 e2e 的三代场景（预置 `audit.jsonl`=`current-line\n`×120、`.1`=`one\n`、`.2`=`two\n`，代人 `3`）预期旧实现得到 `.1`=current、`.2`=two（旧内容残留）且 `.3` 不存在，与断言的 `.2`=one、`.3`=two 不符。
- `0.3.44` 下 `RCC_AUDIT_ROTATE_GENERATIONS=0`、`17`、`x` 完全不被读取：e2e 期望的退出码 2、stderr 含变量名、零模型请求与 `fresh-*.jsonl` 不存在都会失败（旧实现会继续运行并成功创建审计文件）。
- 以上修前失败由 `0.3.44` 代码路径对照得出，未单独重建旧版本二进制复跑；0.3.45 上对应两个测试均已通过。

## 三、风险与决策

1. 默认兼容：`RCC_AUDIT_ROTATE_GENERATIONS` 缺省按 `1` 处理，只有额外设置时才改变备份数量；旧脚本与现有 `test_rules_audit_rotation_and_lock_sidecar` 的 `.1` 断言继续成立。
2. 失败闭合位置：`check_audit_path` 在 `audit_max_bytes()?` 之后立刻调用 `audit_generations()?`，非法值在打开审计文件/锁之前及模型请求之前返回退出码 2；`append_audit_line` 也重新读取，防止同一进程运行期间环境被改后绕过校验。
3. 上限与类型：使用 `usize` 解析并只接受 `1..=16`，负数、非数字、空串、超大数都落到同一条错误文案；上限 16 限制磁盘占用增长。
4. 链接防护：对全部 `FILE.1..N` 槽调用 `symlink_metadata`，拒绝 `files::linked(&meta)` 或 `!meta.is_file()`；与审计文件/锁文件的链接拒绝口径一致。
5. 原子顺序与部分失败：先完整预校验再删除 `.N`、逆序改名；任何槽非法时在删除前返回，避免半轮转状态。若删除或改名本身失败（例如权限/外部占用），返回 `rotating audit file failed` 并按既有预检/结果失败路径处理。
6. 顺序与缺口：逆序移动只处理存在的槽，缺失的中间槽跳过，因此稀疏备份（仅 `.1` 与 `.3`）也能正确空洞保留地移动到 `.2`/`.4` 后腾出 `.1`；`.N` 存在才删除，避免无谓的 `remove_file` 错误。
7. 锁与并发：轮转仍在 `<FILE>.lock` 独占锁内进行，不新增锁文件；外部非协作进程不在锁保护范围，未新增多进程并发压力测试。
8. 不压缩：本批不引入压缩依赖或改变备份文件格式；“压缩轮转”保留在 OPEN-ITEMS · PERM-03 剩余项中。

## 四、实现期修正

- 首次 `apply_patch` 以工作区根解析路径，补丁写了 `Cargo.toml` / `src/permissions.rs` 而缺少 `r-claude-code/` 前缀，被工具整体拒绝且零改动；改为工作区相对路径后一次落地。
- 升级版本后先执行 `cargo check --offline --all-targets` 刷新 `Cargo.lock` 的 `rcc` 版本，随后 `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 首跑全绿；`tests/rules.py` 单套件首跑 `Ran 18 tests ... OK`，无行为修正。
- `THIRD-PARTY.md` 因版本头漂移以 `python scripts/third_party.py` 重生成，`--check` 随之为 OK（仅首行版本变化）。

## 五、结果

- Rust：140 个单测 + 11 个离线集成 = 151（0.3.44 为 139 + 11 = 150），`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 241 项（0.3.44 为 240，+1 条 e2e，`rules` 由 17 增至 18）；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 241 tests ... OK`（29.780s / 30.559s）；`scripts/coverage.py` 再跑一轮 `Ran 241 tests ... OK`（35.482s）。
- 覆盖率：`scripts/coverage.py` 通过，`10110/10867 lines; required 85.0%` = 93.03%（0.3.44 为 10055/10811 = 93.01%）。
- Release：`rcc --version` → `rcc 0.3.45`；`target/release/rcc.exe` 10,797,056 字节（10.30 MiB；0.3.44 为 10,783,744 字节 / 10.28 MiB）。
- 合计测试 392 项（Rust 151 + Python 241）。
- `python scripts/third_party.py --check`：`THIRD-PARTY.md` 头行 `rcc 0.3.45`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses。

## 六、未实测与边界

- 未重建 `0.3.44` 二进制复跑修前失败样本；修前差异依据旧代码路径（仅轮转 `.1`、不读取新环境变量）推断，新行为的正反用例均已在 0.3.45 实测。
- 不压缩、不归档；超过配置代数的最旧备份在下次轮转时被删除，没有总字节上限、自动清理或导回工具，`OPEN-ITEMS · PERM-03` 的“压缩轮转”仍开放。
- 只在 RCC 进程的 `<FILE>.lock` 内做预校验与删除/改名；外部非协作进程仍可在校验与改名之间替换备份槽，未做并发争用压力测试。
- 轮转仅调用 `remove_file` / `rename`，不额外同步目录或文件；真实断电下目录项持久性未验证。
- 仅在 Windows 11 x86_64 MSVC 本地实测；Linux/macOS 未原生运行本批测试，依赖同一份 Rust 单元与跨平台 Python 套件。
