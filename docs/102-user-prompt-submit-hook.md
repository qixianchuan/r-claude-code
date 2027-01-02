# 102 · UserPromptSubmit hook：模型请求前的提示词闸门（HOOK-02）

日期：2027-01-02 · 版本：`0.3.61` · 平台：Windows 11 x86_64 MSVC（本地实测）

## 一、问题

Hooks 此前只有 `PreToolUse` / `PostToolUse` / `Stop` 三个事件，用户输入进入模型请求前没有任何项目级闸门。需要在 `--trust-hooks DIR` 的显式信任范围内补上第四个事件 `UserPromptSubmit`：在模型请求前运行项目 hook，按既有输出协议放行或拒绝本次输入。

## 二、行为

1. **配置**：`.rcc/hooks.json` 新增可选数组 `UserPromptSubmit`，条目仍为 `command` + 可选 `timeout_ms` + 可选 `matcher`；`matcher` 只允许省略或 `*`（此事件没有工具语义，其它值在加载时报 `Invalid hook matcher`）。每类最多 16 条，四类合计最多 32 条；命令长度、超时范围与配置上限沿用既有校验。
2. **触发位置**：`ask` 在构造好 `Registry`/`Hooks` 之后、创建事件 sink 与调用 `try_run` 之前运行 `Hooks::user_prompt_submit(prompt, &stop)`。被拒绝时不发起任何模型请求、不写入工具结果或会话；`--trust-hooks` 未传入时 `Hooks::empty()` 直接放行，默认行为不变。子代理不运行项目 hooks，本事件也不在子代理内触发。
3. **事件数据**：子进程串行执行，工作目录为可信 `DIR`，使用当前用户权限、无沙箱；环境变量 `RCC_HOOK_EVENT=UserPromptSubmit`、`RCC_HOOK_TOOL` 为空串、`RCC_HOOK_PAYLOAD` 为 JSON `{"event":"UserPromptSubmit","prompt":"<截断到 1024 字符>"}`；stdin 写入同一 JSON（`prompt` 字段上限 3800 字符、整体 ≤16 KiB）。单 hook 默认 5 s（可按条目设 100..30000 ms），每流保留 32 KiB、合并读取上限 4 MiB；若配置 `total_timeout_ms`，本事件与同一问题的 Pre/Post/Stop 共享同一份预算，只按 hook 实际运行时长扣减。
4. **输出与裁决**：空 stdout 或 `{"decision":"allow"}` 放行；`{"decision":"block","reason":"..."}`、非零退出、超时、启动失败、截断、非法 JSON/decision 均 fail-closed，按既有 `decision_outcome` 返回阻断原因（错误详情截断到 300 字符）。`allow` 携带的 `updated_input` 在只读事件上被忽略；本批不把 stdout 拼进用户输入，也不改写提示词。
5. **拒绝的呈现**：`rcc::Status` 新增 `Blocked`（退出码 2）。`-p` 模式向 stderr 打印 `Hook blocked: <reason>` 并以 2 退出；`chat` 模式向 stderr 打印 `Hook blocked: <reason>; turn not saved` 后继续等待下一条输入，不保存该轮对话。运行期间被取消（`stop` 置位）按 `Cancelled` 处理。
6. **不变量**：只增加拒绝能力，不授予任何权限、不绕过权限门；未开启 `--trust-hooks` 或配置没有 `UserPromptSubmit` 时零进程、零行为变化；既有 Pre/Post/Stop 的裁决、改写链、预算与测试保持不变。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` | 通过，无格式差异 |
| `cargo clippy --locked --offline --all-targets -- -D warnings` | 通过 |
| 定向单测 `cargo test --locked --offline hooks::tests` | 17 项通过（新增 `user_prompt_submit_blocks_and_fails_closed`） |
| `python tests/hooks.py -v` | 18 项通过（新增 3 个 e2e：拒绝/非法输出/无信任对照、stdin/env 载荷与 allow、chat 拒绝后继续且不保存） |
| `cargo test --locked --offline` | 通过：164 单测 + 11 离线集成 = **175**（0.3.60 为 163 + 11 = 174） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Debug/Release 两轮各 `Ran 265 tests ... OK`（12 个文件；0.3.60 为 262） |
| `python scripts/coverage.py` | `COVERAGE_EXIT=0`；LLVM 行覆盖 **11824/12633 = 93.60%**（门槛 85%；0.3.60 为 11719/12519 = 93.61%），coverage 轮 Python `Ran 265 tests in 53.019s` OK |
| Release 构建 | `cargo build --locked --offline --release` 通过；`rcc --version` 输出 `rcc 0.3.61`；`target/release/rcc.exe` **10,829,312 字节（10.33 MiB）** |
| `python scripts/third_party.py --check` | 默认 Cargo 环境下通过：196 crates、196 with text、0 without text、113 text blocks、0 undetermined licenses |
| 基线差异 | `0.3.60` 的 `Config` 不含 `UserPromptSubmit` 字段，加载该配置会被 `deny_unknown_fields` 拒绝（`Invalid .rcc/hooks.json`，退出码 2）；本批后可加载并在模型请求前阻断 |

## 四、为什么不是别的做法

- **只做闸门，不做提示词改写/附加上下文**：既有 rcc hooks 采用严格 JSON 决策协议（不是 Java 版的 exit 2/stdout 文本协议）；本批保持同一协议，只允许放行或拒绝，避免 stdin/stdout 语义分叉。需要改写或补充上下文的场景留待单独设计字段与预览，不在本批偷偷改变用户原话。
- **fail-closed**：与 `PreToolUse`/`Stop` 一致；非零退出、超时、截断、非法 JSON 都视为拒绝，避免 hook 失效时静默放行敏感输入。hook 只能拒绝不能放行，不参与权限裁决，因此不可能绕过文件/Shell 授权。
- **在 `ask` 内、所有模型请求之前执行**：`-p` 与 `chat` 两个入口共用同一条路径，不复制 UI 逻辑；拒绝发生在 `events`/provider 之前，e2e 断言请求数为 0。放在 `Registry` 构造之后是为了复用它已加载的 `Hooks` 与同一问题内的共享预算；`--share-project` 的本地只读扫描仍会先完成，但不发起模型请求。
- **无 matcher 语义**：没有工具可匹配；沿用 `validate_entries(..., false)` 只接受省略或 `*`，避免把 `matcher:"Read"` 误认为过滤条件。`UserPromptSubmit` 计入四类事件总数上限，不新增配置开关。
- **独立 `Status::Blocked`**：与协议错误/取消/限额分开，CLI 才能返回明确的 2 并在 chat 中继续循环而不误报 `Cancelled` 或 `ProtocolError`。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/hooks.rs` | `Config.user_prompt_submit` 解析与校验；新增 `Hooks::user_prompt_submit`、`prompt_payloads`；单测 `user_prompt_submit_blocks_and_fails_closed` 与 payload/非法 matcher 断言 |
| `src/main.rs` | `ask` 在 `try_run` 前调用 `user_prompt_submit`；阻断时恢复 `denials` 并返回 `Status::Blocked` + `Message::Meta("Hook blocked: ...")`；`main` 打印原因并退出 2；`USAGE` 同步第四个事件 |
| `src/repl.rs` | 处理 `(Status::Blocked, Some(Message::Meta(reason)))`：打印原因并继续，不保存本轮 |
| `src/lib.rs` | `Status::Blocked`（退出码 2，显示 `Blocked by UserPromptSubmit hook`） |
| `tests/hooks.py` | 3 个新 e2e：模型前拒绝与非法输出失败闭合、stdin/env 载荷与放行、chat 拒绝后继续且不落盘 |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.60` → `0.3.61` |
| `THIRD-PARTY.md` | 版本头随 `0.3.61` 重新生成，`--check` 通过 |

## 六、验收条件

- `hooks.json` 配 `UserPromptSubmit`（省略或 `*` matcher）时：block 决策在模型请求前失败闭合，`-p` 退出码 2 且 stderr 含 `Hook blocked: <reason>`，服务器收到的请求数为 0；不带 `--trust-hooks` 时请求照常发出。
- stdin 收到 `{"event":"UserPromptSubmit","prompt":"..."}`，env payload 同字段且截断上限 1024 字符；非法输出/非零退出/超时/截断均按阻断处理；`allow` 放行并照常请求模型。
- `chat` 中阻断后打印 `Hook blocked: ...; turn not saved` 并继续处理后续输入，本轮不进入会话。
- 未配置或未信任 hooks 时行为与 `0.3.60` 逐字节不变；全量门禁通过：Rust 164 + 11 + Python 265 = **440**，覆盖率 93.60%。

## 七、已知边界

- 只支持放行/拒绝，不支持改写提示词或把 stdout 作为附加上下文；`updated_input` 被忽略。
- 同步执行：Ctrl+C/ESC 要等当前 hook 批次、单 hook 超时或共享预算耗尽；无异步 hooks、无跨用户问题共享预算（沿用 `0.3.51` 的问题内共享）。
- `UserPromptSubmit` 在 `Registry` 构造与 `--share-project` 本地快照扫描之后、模型请求之前执行；`--trust-hooks` 的显式信任仍是运行任意项目命令的边界，hook 命令无沙箱。
- 子代理不运行项目 hooks，本事件也不会在子代理内部提示词上触发；`--resume` 不能与 `--trust-hooks` 同用。
- 本地仅在 Windows 11 x86_64 MSVC 实测；全部测试使用离线脚本与回环合成服务，未调用真实模型。
