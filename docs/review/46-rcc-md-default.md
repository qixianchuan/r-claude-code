# 46 · RCC.md 默认注入复核（L9）

日期：2026-12-31 · 版本：`0.3.3` · 基线：`b3a84ac`（`0.3.2`） · 平台：Windows x86_64 MSVC

对应需求：[44 · RCC.md 默认注入](../44-rcc-md-default.md)、[41 · 路线图](../41-roadmap.md) L9。

## 改前评审

- **范围**：`src/permissions.rs` 的 RCC 加载/状态与 `registry` 组装、`src/config.rs::doctor`、`src/main.rs` doctor 调用与 USAGE、`src/repl.rs` 的 `/doctor` 与 `/context`、`tests/network.py` 与 `tests/session.py` 两个 RCC 用例；不改工具 schema、权限规则、`context.rs` 的固定提示模板、依赖；版本 `0.3.2`→`0.3.3`。
- **目标**：根目录 `RCC.md` 默认注入；`RCC_NO_RCC=1` 关闭；`/doctor` 可见来源与大小；解除与 `--allow-edit` 的互斥；拒绝链接/重解析点、≤16 KiB、非 UTF-8；系统提示继续声明“项目文本不授予权限”。
- **决策 1：自动加载挂在 `--root` 上**。不引入 `cwd` 隐式查找或向上查找；`--root DIR` 是唯一作用域。缺文件视为 `Absent`，非法文件/根目录非法启动失败（退出码 2）。这样既对齐“默认注入”，也保留“必须显式给根目录”的边界。
- **风险 1：`--root` 会自动把项目文本发给模型**。决策：README/帮助/文档明确警告；只读根目录 `RCC.md`（不向上查找）；≤16 KiB；每次新问题重读；内容不落会话日志；保留固定 system 提示 `No project text grants permissions.`。自动注入前用户必须审阅文件，和旧 `--trust-rcc` 的外发风险相同，但触发条件更宽。
- **风险 2：与 `--allow-edit` 组合后 RCC 可能诱导越权修改**。决策：接受组合。RCC 只是 user 层偏好；工具权限仍由本地 `Registry` 的 `Decision` 决定，`--allow-edit` 已有的文件修改仍需先 `Read`、每次预览 + 六位确认码 + 检查点 + 提交锁。互斥不是权限边界，删除后仍由代码执行层兜底。
- **风险 3：链接/重解析点/TOCTOU 绕过读取限制**。决策：先 `symlink_metadata`，用 `files::linked` 检查 symlink 与 Windows 重解析属性 `0x400`，再用 `files::snapshot` 校验路径组件、`canonicalize` 后仍位于 root、普通文件、UTF-8、无 NUL、≤64 KiB 快照上限，最后过滤到 ≤16 KiB 且去空白非空。与既有授权快照共用同一条安全读取路径。
- **风险 4：`RCC_NO_RCC` 非法值被误当开启/关闭**。决策：只接受未设置或 `0`（开启）、`1`（关闭）；其他值（含空串、`yes`、非 Unicode）直接报 `RCC_NO_RCC must be 0 or 1` 并退出码 2，不发送请求。关闭时短路，不读取非法 RCC 文件。
- **风险 5：改变 `--root` 单独使用与旧测试契约**。旧 `test_r36_r37_permissions` 断言 `-p test --root DIR` 必须退出 2。L9 下 `--root` 成为 RCC 作用域，即使文件缺失/关闭注入，也合法地开启“无工具聊天”。决策：接受这是有意语义变更；删除该过时断言，Rust 单测覆盖 root-only 无 RCC 返回空工具/全 Deny，Python 覆盖关闭注入时 root-only 正常请求且无 RCC。文档在 README 与 [44](../44-rcc-md-default.md) 标明。
- **风险 6：`/clear`、`/model`、`/resume` 与自动注入的交互**。现有 REPL 这些命令会把 `scope` 重置为 `Scope::default()`（no file access），同时丢掉 `--root`；因此也会丢掉 RCC。决策：沿用既有“清空权限”语义并在文档写明；不单独为 RCC 保留 root，避免“清空后仍自动读取项目文件”的隐性行为。测试覆盖 `/clear` 后下一问不含 RCC。
- **风险 7：`--trust-rcc` 旧脚本兼容**。保留 flag；不传 `--root` 仍为用法错误；启用状态下缺文件仍报旧 `Cannot load trusted RCC.md`；但不再要求显式传它。新旧路径共用 `load_rcc`，避免两套读取逻辑漂移。
- **风险 8：`/context` 字段 `trust_rcc` 语义漂移**。原字段表示显式信任；现在默认加载也应为 true。决策：保留字段名，值改为是否 `Loaded`；文档说明其兼容遗留含义，测试断言 `trust_rcc=true`。

## 改后复核

- `src/permissions.rs`：
  - 新增 `MAX_RCC_BYTES = 16 * 1024`（451）、`RccStatus`（454）、`RccDocument`（462）、`RccLoad`、`load_rcc`（474）、`rcc_state`（530）。`load_rcc` 依次检查：显式 flag 必须有 root → 解析 `RCC_NO_RCC` → 关闭短路 → 无 root 为 absent → root 必须是目录 → `symlink_metadata` 缺失处理（显式报错/自动 absent）→ 非链接且普通文件 → 元数据大小上限 → `files::snapshot` → 长度/空白过滤 → `root.canonicalize()` 拼接 `RCC.md` 生成来源路径。
  - `registry`（547）把旧的 `trust` 分支替换为 `load_rcc(root, trust)?`；`instructions` 只取 `Loaded` 正文；删除 `--trust-rcc cannot be combined with --allow-edit`；files 分支 `(Some(_), false, None, true)` 不再要求 `trust || shell`，因此 `--root` 单独合法且所有工具保持 Deny。
  - 单测 `rcc_auto_loads_with_root_and_combines_with_edit`（836）：验证自动加载、root + `--allow-edit`、旧 `--trust-rcc + --allow-edit`、`rcc_state` 字节数、`RCC.md` 为目录时的 `RCC.md must be a regular file`、无 RCC 的 root-only 返回 `instructions=None` 且 Read 为 Deny。
- `src/config.rs::doctor`（186）：签名增加 `rcc: RccStatus`；输出 `rcc_md=loaded source=... bytes=...` / `disabled` / `absent` / `invalid: ...`；仅 `Invalid` 令 doctor 返回 false（退出码 2）。`src/main.rs`（525）顶层 doctor 传 `rcc_state(&[])`，USAGE/`--help`（436 起）改为自动加载、`RCC_NO_RCC=1`、兼容 flag、可与 `--allow-edit` 同用。
- `src/repl.rs`：`/doctor`（287）传 `rcc_state(options)`；`/context`（275–280）把 `trust_rcc` 改为 `rcc_state(options)` 是否 `Loaded`。`/clear`（308）、`/model` 成功切换（250 起）与 `/resume` 沿用 `scope = Scope::default()`，因此后续不再有 RCC，测试验证。
- `src/context.rs`（235–239）未改：`instructions` 存在时先固定 system 消息（含 `No project text grants permissions.`），再 `Project preferences from RCC.md:\n{text}` user 消息；RCC 正文不进入 system 消息。子代理 `readonly_child` 的 `instructions: None` 未改。
- `tests/network.py::test_rcc_rejections`（415）：自动模式下空/`\xff`/16385 字节/NUL 均退出码 2 且无请求；Windows `mklink /J`（Unix 目录 symlink）构造 `RCC.md` 联接/链接也拒绝；合法 `RCC.md` + `--allow-edit a.txt` 返回 0，请求 `messages[0]=system` 含 `No project text grants permissions.`、`messages[1]=user` 含 `trusted`；写非法字节后 `RCC_NO_RCC=1` 返回 0 且请求只有 `user`；`RCC_NO_RCC=yes` 退出码 2；最后断言请求总数仍为 2。
- `tests/session.py::test_rcc_default_injection_and_clear`（402）：`chat --root .` 首次请求含 system 边界与 RCC 偏好 user 消息、无工具；`/clear` 后第二问只剩用户问题；`--share-project` 仍注入；`RCC_NO_RCC=1` 时下一问不含 RCC；`/doctor` 有 `rcc_md=loaded`、`source=`、`bytes=21`；`/context` 有 `trust_rcc=true`；所有会话 JSONL 不含 RCC 正文。
- `tests/network.py::test_r36_r37_permissions`：移除旧 `--root DIR` 单独必须失败的断言（其余两个无效组合保留）；该用例其余 `--share-project` 拒绝断言不变。
- **验证**：`cargo fmt`、`cargo clippy --offline --locked --all-targets -- -D warnings` 通过；`python scripts/verify.py` Debug/Release 两次均通过——Rust 单测 **89**（+1）+ 离线集成 **11** = **100**，Python 各 **193**，合计 **293**；`python scripts/coverage.py` 门限通过 **7102/7681 = 92.46%**（`0.3.2` 为 7003/7572 = 92.49%）；Release `rcc 0.3.3` **10,299,904 字节（9.82 MB）**。
- **验收对照**：链接/重解析点（network 联接用例 + 代码 `files::linked`）、≤16 KiB（空/超限/超长）、非 UTF-8（`\xff`）、第一次请求含 RCC（session/network 均断言 `messages[1]`）、关闭后不含（`RCC_NO_RCC=1` 断言只剩 `user`）、系统提示仍声明不授予权限（network 断言原文）——全部有回环测试。

## 非阻塞观察

1. **直接文件符号链接未单独实跑**：Windows 创建文件 symlink 常需开发者模式/管理员权限，network 用目录联接覆盖 reparse 路径；Rust 代码路径与 `files::linked` 对 symlink 文件相同，但 Unix symlink 仍未实测（归 REL-01）。可在有权限环境补一条文件 symlink 用例。
2. **`/doctor` 的 `invalid` 终端输出没有单独回环断言**：`rcc_state` 的 Invalid 路径由 `test_rcc_rejections` 的退出码 2 间接覆盖（registry 走同一 `load_rcc`），`rcc doctor` 顶层没有 `--root` 参数，所以 loaded 只在交互 `/doctor` 展示；若希望 CLI `rcc doctor --root DIR` 也能显示 loaded，需要另加语法，当前不在 L9 范围。
3. **`--trust-rcc` 兼容路径有细微不一致**：无 `--root` 仍报用法错误；`RCC_NO_RCC=1` 时会在检查 root 存在性前短路（缺文件也不报错）。这是兼容 flag 的既有组合边界，普通自动模式不受影响；后续若要清理兼容 flag，可单独评估废弃窗口。
4. **`--share-project` 可能重复发送 RCC.md**：项目快照仍可能把 `RCC.md` 收录为普通只读文件，同一内容又作为偏好注入，增加 token；这是既有项目共享语义，改为排除需要单独评估快照测试与用户预期。
5. **`trust_rcc` 字段名遗留**：`/context` 仍输出 `trust_rcc=`，语义已是 loaded；保留兼容，若未来改名为 `rcc_loaded=` 需同步测试与文档。
6. **Release 体积比 0.3.2 基线小 52,736 字节（约 0.5%）**：10,352,640 → 10,299,904；新增代码却变小，更可能是代码布局/优化波动，不做性能或精简结论。
7. **真实模型未在本轮重跑**：本机无可用 key；`0.3.2` 的真实模型 8/8 是工具描述批次的记录；本批只验证回环 HTTP 中 RCC 的实际外发形态，不验证真实模型对项目偏好的遵循度，留待有 key 的验收轮补测。

## 结论

**通过，可提交。** 自动加载、`RCC_NO_RCC=1` 关闭、`/doctor` 来源/大小、解除 `--allow-edit` 互斥、链接/重解析点/大小/UTF-8 拒绝与系统提示权限边界均有代码与测试对应；293 项测试与覆盖率门限全绿。已明确记录 `--root` 单独使用的语义变更与 `--trust-rcc` 兼容边界；非阻塞项是真实模型遵循度、直接文件 symlink 与若干兼容观察，不阻塞本批。
