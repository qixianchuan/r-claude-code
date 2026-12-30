# r-claude-code

用 Rust 开发终端编程助手。以 [j-claude-code](https://gitee.com/qixianchuan/j-claude-code) 的行为和回归案例为参考，先在本地验证一轮完整的模型与工具交互。

**当前：M2 · 0.1.0-rc.1**。支持 OpenAI Chat Completions 流式协议、逐文件只读授权、Ctrl+C 和离线演示。Windows 回归使用本地模拟服务，尚未用真实供应商账号验收。没有写文件、执行命令或会话持久化功能。

## 构建与运行

安装 Rust stable（2024 edition），首次构建需联网取得 Cargo.lock 指定的依赖。仓库根目录运行：

```sh
cargo build --locked --release
./target/release/rcc demo
```

预期正文：`蓝色`。演示使用脚本和内存文件，无需密钥。已构建的 Windows 程序可直接运行 `.\target\release\rcc.exe demo`。

如果使用本项目开发机上的独立工具链，构建前在当前 PowerShell 会话执行（常规 Rust 安装跳过）：

```powershell
$env:RUSTUP_HOME = "$env:LOCALAPPDATA\rcc-dev\rustup"
$env:CARGO_HOME = "$env:LOCALAPPDATA\rcc-dev\cargo"
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
```

## 询问模型

通过环境安全注入 `OPENAI_API_KEY`，设置 `OPENAI_MODEL` 为服务支持的模型 ID。`OPENAI_BASE_URL` 默认为 `https://api.openai.com/v1`，程序追加 `/chat/completions`。可指定可信 HTTPS 地址或本机回环 IP 的 HTTP 地址。客户端不跟随重定向、不读取系统代理。只支持单选 SSE，要求 `finish_reason` 和 `[DONE]`；完整校验后一次打印答案。

```powershell
.\target\release\rcc.exe -p "解释 Rust 中的所有权"
.\target\release\rcc.exe -p "请读取 Cargo.toml 并列出依赖" --root . --allow-read Cargo.toml
```

**数据边界**：问题与授权的相对文件名会发送给所配置的服务，工具调用成功后还会发送相应内容。只选择愿意分享的文件，避免 `.env`、密钥和私人数据。不传文件参数时不提供工具。可重复 `--allow-read`，最多 8 个 UTF-8 文件，每个不超过 64 KiB。启动时读取快照，拒绝父路径、子目录链接和 Windows 重解析点。请选择稳定可信的根目录，避免授权期间并发替换路径。

每次最多 8 次请求，每次 90 秒、4 MiB、16 个工具调用。请求等待时可按 Ctrl+C。退出码：0 成功、2 配置或授权错误、3 协议错误、4 轮次耗尽、5 网络或服务错误、130 取消。

## 回归测试

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/network.py -v
```

最后一项使用 Python 3 标准库，在回环地址启动模拟服务并调用 debug 程序；设置 `RCC_TEST_RELEASE=1` 可改测 release 程序。Windows 取消用例会启动独立控制台。无需真实 API Key。

## 阅读顺序

1. [学习笔记：从一次工具调用学习 Rust](docs/01-learning.md) — 追踪数据归属、取消时机和异常响应。
2. [分阶段实施计划](docs/02-plan.md) — 每阶段的范围、取舍和完成条件。
3. [验收案例](docs/03-acceptance.md) — 先约定预期行为，实现后逐项验证。
4. [Java、Codex 和 Goose 源码比较](docs/04-research.md) — 等待工具执行时如何取消。
5. [M1 需求规格](docs/05-srs.md) — 输入输出、轮数和异常规则。
6. [架构决策记录](docs/06-adr.md) — 设计选择与重新评估条件。

7. [M2 研究和验收合同](docs/07-m2.md) — SSE、取消与授权范围。
8. [M2 20 轮记录](docs/08-rounds.md) — 每项依据、改动与测试。

源码从 [CLI](src/main.rs) 进入[运行循环](src/lib.rs)，对照[模型请求](src/provider.rs)、[SSE](src/stream.rs)和[文件快照](src/files.rs)。测试见[离线用例](tests/offline.rs)与[网络用例](tests/network.py)。
