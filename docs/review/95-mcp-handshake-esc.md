# 95 · MCP 握手与列表阶段 ESC 取消复核

日期：2027-01-02 · 版本：`0.3.49` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · MCP-02](../OPEN-ITEMS.md)；设计稿：[90 · MCP 握手与列表阶段的 ESC 取消](../90-mcp-handshake-esc.md)。

## 一、范围

- 实现：`src/mcp/mod.rs` 的 `request` 增加 `interactive` 开关并抽出 `request_cancelable`，`list_tools` 透传开关，`call_stdio` 的初始化握手与列表等待按 `interactive` 接入 `editor::cancel()`；`call_tool` 的既有取消分支与 close 的 `false` 参数不变。
- 输入/帮助：`src/main.rs` 的 `--mcp-config` 帮助文本追加增强终端 ESC 取消说明；所有非交互调用点（`run_action`、`perform_stdio`、`list_stdio`、`Bridge::load`、close）保持 `interactive = false`。
- 测试：新增 1 个 Rust 单测 `request_cancellation_preempts_handshake_and_list_waits`；未新增或修改 Python 用例，因此 Python 总数保持 243，MCP 专项 21 项（`mcp` 9 + `mcp_stdio` 12）通过。
- 版本：`Cargo.toml` / `Cargo.lock` 升至 `0.3.49`；`THIRD-PARTY.md` 头行重新生成；分支 `feat/0.3.49`，基线 `f2564bc`（`0.3.48`）。

## 二、修前失败样本

- `0.3.48` 的 `request` 只有 `tokio::signal::ctrl_c()` 与 `timeout` 两个分支，没有取消 future 参数。按旧代码推演增强终端的握手/列表场景：初始化或 `tools/list` 服务器延迟响应时，用户按 ESC 不会命中任何分支，调用一直等到 `timeout_ms`（配置范围 10..=30000 ms），再返回 `Error::Timeout`（CLI 退出码 5，Agent 侧 `CallFailure::Timeout`）；此时 `call_stdio` 里的 `call_tool` 专用 `select!` 尚未执行。
- 新单测 `request_cancellation_preempts_handshake_and_list_waits` 依赖本批新增的 `request_cancelable` 签名，在旧代码上无法编译；它锁定的是新 helper 的取消优先与完成优先语义，不能作为旧二进制的运行时复现。
- 以上修前差异由 `0.3.48`（`f2564bc`）代码路径对照推演，未单独重建旧版本二进制，也未进行真实终端 ESC 注入复跑。

## 三、风险与决策

1. 交互开关必须显式：只有 `Bridge::call` 在 live 且 `Raw::enter()` 成功后把 `interactive` 传为 `true`；非交互路径使用 `pending()`，不消费键盘事件，避免 `rcc mcp` CLI 或启动期发现与终端输入争抢。
2. 取消优先级固定为 `biased; cancel → ctrl_c → timeout`：取消就绪时即使请求也已完成或刚好超时，也返回 `Error::Cancelled`，确保语义可预测并与既有 `call_tool` 的 `biased` 顺序一致。
3. 抽出 `request_cancelable` 接收任意 `cancel` future：取消逻辑集中维护，也让普通 `#[tokio::test]` 用 `ready(())` 与 `pending()` 做确定性断言，无需真实终端、计时或服务器。
4. 透传范围限定为 `list_tools` 与 `call_stdio` 的握手/列表：既覆盖两次等待，又保持 `call_tool` 的“发送 `notifications/cancelled` + 等 50 ms + close”路径不变；不引入新的取消阶段或额外协议消息。
5. 所有 `client.close()` 请求固定 `false`：避免取消后清理阶段再次响应 ESC；清理仍受原 timeout 约束，不会无限阻塞。
6. 错误映射与退出码沿用既有链路：`Error::Cancelled` → `CallFailure::Cancelled` → `Bridge::call` 置 `stop = true` → `main.rs` 的 `Outcome::Cancelled`；子进程仍由 `finish_stdio` 等 200 ms 后 `kill_child` 终止进程树，非空 stderr 仍输出净化诊断。
7. 不新增 Python/PTY e2e：本机未安装可选依赖 `pywinpty`，无法使用 `scripts/pty_smoke.py`；交互层新增逻辑是 `request_cancelable` 与参数透传，单测精确覆盖取消优先级，其余由既有 MCP 套件回归。
8. 版本与帮助文本同步：`--mcp-config` 帮助说明 ESC 可取消进行中的 MCP 握手、工具列表或调用；`Cargo.toml`/`Cargo.lock` 升至 `0.3.49`，`THIRD-PARTY.md` 只更新头行版本。

## 四、实现期修正

- 本批无实现期行为修正：补丁落地后 `cargo check --offline --all-targets` 通过；`cargo fmt` 格式化后 `--check` 通过；`cargo clippy --locked --all-targets -- -D warnings` 与 `cargo test --locked` 首跑全绿（145 单测 + 11 离线集成），新单测 `request_cancellation_preempts_handshake_and_list_waits` 首次运行即通过。
- 专项 `python -m unittest discover -s tests -p "mcp*.py" -q` 通过（`Ran 21 tests ... OK`）。
- `python scripts/third_party.py` 重新生成 `THIRD-PARTY.md`（仅头行版本 `rcc 0.3.49` 变化），`--check` 通过。
- `scripts/verify.py` 与 `scripts/coverage.py` 首跑全绿，无额外修复。

## 五、结果

- Rust：145 个单测 + 11 个离线集成 = 156（0.3.48 为 144 + 11 = 155，本批 +1 个单测），`cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` 全部通过。
- Python：12 个文件 243 项（与 0.3.48 相同，无新增/修改用例）；MCP 专项 `mcp*.py` 21 项通过；`scripts/verify.py` 在 Debug 与 Release 两轮均 `Ran 243 tests ... OK`（42.479s / 39.438s），`VERIFY_EXIT=0`；`scripts/coverage.py` 再跑一轮 `Ran 243 tests ... OK`（50.134s），`COVERAGE_EXIT=0`。
- 覆盖率：`scripts/coverage.py` 门禁通过，`10337/11101 lines; required 85.0%` = 93.12%（0.3.48 为 10297/11059 = 93.11%）。
- Release：`rcc --version` → `rcc 0.3.49`；`target/release/rcc.exe` 10,822,144 字节（10.32 MiB；0.3.48 为 10,856,448 字节 / 10.35 MiB）。
- 合计测试 399 项（Rust 156 + Python 243）。
- `python scripts/third_party.py --check`：`THIRD-PARTY.md` 头行 `rcc 0.3.49`，196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses。
- 新单测结果：`request_cancelable(30_000, pending::<Result<(), ()>>(), Error::Protocol, ready(()))` 返回 `Err(Error::Cancelled)`；`request_cancelable(30_000, ready(Ok::<u8, ()>(7)), Error::Protocol, pending::<()>())` 返回 `Ok(7)`。

## 六、未实测与边界

- 没有新增真实终端/伪终端 ESC 注入的 Python e2e；本机 `python -c "import winpty"` 为假，`scripts/pty_smoke.py` 的可选依赖未安装。真实终端里 `Bridge::call`（live → `interactive = true`）到 `editor::cancel()` 的端到端按键路径未在本批自动化覆盖，仅有 helper 单测与代码路径审查；中文输入法、窄屏、跨终端等终端边界仍归 TERM-01/REL-01。
- 启动期 `Bridge::load` 的工具发现先于 REPL 进入 raw，仍是非交互路径（只监听 Ctrl+C 与 timeout）；`rcc mcp` CLI、`-p` 与非 TTY 调用也不提供 ESC。
- 握手/列表阶段取消不发送 `notifications/cancelled`；future 被丢弃后等待子进程 200 ms，仍存活则 `kill_child` 终止进程树（Windows 用 `taskkill /T /F`）。服务器可能只观察到连接关闭或进程结束，不保证其远端清理完成。
- 取消会通过停止标志结束当前 Agent 轮次并以 130 退出；不撤销已发生的远端/本地副作用。
- 未重建 `0.3.48` 二进制复跑修前场景；修前差异基于旧 `request` 仅监听 Ctrl+C 与 timeout 的代码路径推演。
- 未改变其余 MCP-02 边界：HTTP/SSE、持久连接/连接池、resources/prompts/sampling/tasks、OAuth/HTTP 头、超大响应截断前整包解析内存、子代理内不开放 MCP。仅在 Windows 11 x86_64 MSVC 本机实测；其他平台执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
