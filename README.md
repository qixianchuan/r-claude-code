# r-claude-code

用 Rust 开发终端编程助手。以 [j-claude-code](https://gitee.com/qixianchuan/j-claude-code) 的行为和回归案例为参考，先在本地验证一轮完整的模型与工具交互。

**当前：0.2.0-dev.9**。新增进程内 MCP 协议演示。支持显式 Markdown 技能、OpenAI Chat Completions 和 Anthropic Messages 两种协议、请求预算、本地历史摘录、项目指令、流式预览、会话恢复与五种文件工具。默认不授权模型修改文件。Windows 回归使用本地模拟服务，尚未用真实供应商账号验收。暂不支持 Shell。

[审查索引](docs/review/00-index.md) · [未结事项](docs/OPEN-ITEMS.md) · [质量与兼容性](docs/QUALITY.md)

本地 Windows 开发包包括 EXE、源码、测试和文档。`python scripts/verify.py` 自动列出 Python 各模块测试数量。第二批审查记录含[检查点校验](docs/review/10-restore.md)、[会话压力测试](docs/review/12-session-pressure.md)和[定向变异结果](docs/review/15-mutation.md)。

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

## 先在本地搜索（不联网，无需密钥）

```powershell
.\target\release\rcc.exe glob '**/*.rs' --root .
.\target\release\rcc.exe grep '^pub trait Tool' --root src
```

第二条返回 `tools.rs:5:pub trait Tool {`。Glob 用 `/` 分隔相对路径，`*` 不跨目录，`**` 可跨目录。Grep 使用 Rust 正则，按行匹配，行号从 1 开始。模式最多 512 字节，分别显示前 200 个路径、前 100 行，单行最多 200 字符，结果约 32 KB 封顶，截断时标注总量。无匹配显示 `No matches`。

## MCP 离线演示

无需 API Key。官方 Rust SDK 客户端通过内存字节流与程序内的模拟服务交互。每条命令独立连接、发现、列举并关闭。**只支持 `memory`。** 暂不启动 stdio 子进程、不连接 HTTP MCP 服务、不向聊天模型注册这些工具。以下命令不会产生模型费用。

```powershell
.\target\release\rcc.exe mcp status
.\target\release\rcc.exe mcp list
.\target\release\rcc.exe mcp schema openai
.\target\release\rcc.exe mcp schema anthropic
.\target\release\rcc.exe mcp call demo.echo '你好 Rust'
.\target\release\rcc.exe mcp call demo.count '你好 Rust'
```

`demo.echo` 原样返回文本，`demo.count` 统计 Unicode 标量值（示例为 7，含空格）。参数限 1–1024 个非控制字符。每次调用先显示本地参数和六位确认码；核对后输入当次数字回车，直接回车或 EOF 会拒绝。参数会显示在终端，命令行也可能保留在 Shell 历史中，请使用合成数据。

内置默认配置与 [示例配置](examples/mcp-memory.json) 一致。命令 `rcc mcp --config examples/mcp-memory.json list` 显式加载配置；不会自动扫描仓库。`mode` 可选 `discover`（2026-07-28）和 `initialize`（2025-11-25），服务器名在配置内唯一。`schema` 命令仅导出两种模型格式，用于检查转换结果。详见[MCP 学习和验收记录](docs/18-mcp.md)。

## 询问模型

先运行 `rcc doctor`（本地构建使用 `.\target\release\rcc.exe doctor`）。自检只检查目录存在与配置格式，不联网、不打印密钥或服务地址，不验证账号可用性。退出码 2 表示存在配置或目录问题。交互中也可以使用 `/doctor`。

通过环境安全注入所选协议的密钥，模型 ID 以账号实际可用值为准。`RCC_PROVIDER` 默认 `openai`，也可设为 `anthropic` 或 `协议:模型ID`。两种协议的密钥、地址独立，不会自动切换或重试。只向可信服务发送数据；自定义地址允许 HTTPS 或回环 IP 的 HTTP。客户端不跟随重定向、不读取系统代理。

|协议|密钥 / 默认模型|地址|
|---|---|---|
|`openai`|`OPENAI_API_KEY` / `OPENAI_MODEL`|`OPENAI_BASE_URL` 默认 `https://api.openai.com/v1`，追加 `/chat/completions`|
|`anthropic`|`ANTHROPIC_API_KEY` / `ANTHROPIC_MODEL`|`ANTHROPIC_BASE_URL` 默认 `https://api.anthropic.com/v1`，追加 `/messages`；未带 `/v1` 时追加 `/v1/messages`|

OpenAI 要求单选 SSE、`finish_reason` 与 `[DONE]`；Anthropic 使用 `anthropic-version: 2023-06-01`，要求普通文本或客户端工具块、`stop_reason` 和 `message_stop`。`max_tokens` 取窗口的 1/8 向上取整，最多 4096。未支持图片、扩展思考和服务端工具。`-p` 与管道输出在完整校验后一次打印答案。

```powershell
# 已通过环境配置 ANTHROPIC_API_KEY 后
$env:RCC_PROVIDER='anthropic'
$env:ANTHROPIC_MODEL=Read-Host '输入可用的 Anthropic 模型 ID'
.\target\release\rcc.exe models
.\target\release\rcc.exe doctor
.\target\release\rcc.exe chat
```

`models` 只列本地环境定义的默认模型配置，不联网验证。`/model anthropic` 选择该默认配置，`/model openai:模型ID` 可覆盖本次模型。**切换成功会另开会话并清除文件和项目指令授权**；如使用 `--no-save`，旧对话将从内存移除。切换前仅校验本地配置，失败保持原状态。需要接续旧会话时先选择原协议、模型和地址，再用 `/resume ID`。参见[协议设计与验收](docs/15-providers.md)。

```powershell
.\target\release\rcc.exe -p "解释 Rust 中的所有权"
.\target\release\rcc.exe -p "请读取 Cargo.toml 并列出依赖" --root . --allow-read Cargo.toml
```

**数据边界**：问题与授权的相对文件名会发送给所配置的服务，工具调用成功后还会发送相应内容。只选择愿意分享的文件，避免 `.env`、密钥和私人数据。不传文件参数时不提供工具。可重复 `--allow-read`，最多 8 个 UTF-8 文件，每个不超过 64 KiB。启动时读取快照，拒绝父路径、子目录链接和 Windows 重解析点。请选择稳定可信的根目录，避免授权期间并发替换路径。

## 使用 Skills

`skills`（复数）离线列出或预览，`skill`（单数）会把选中技能的正文、显式指定的参考资料和任务发给当前模型。先预览再调用。两个内置示例已经编译进 EXE，单独使用 EXE 也能运行。

```powershell
.\target\release\rcc.exe skills
.\target\release\rcc.exe skills builtin:rust-review
.\target\release\rcc.exe skill learning-driven-development '为会话导出功能设计验收计划'
.\target\release\rcc.exe skill rust-review --ref checklist.md '审阅以下代码：fn main() {}'
```

单次 `skill` 不提供项目工具。需要审阅本地源码时，在 `chat` 中单独授权。例如本仓库：

```powershell
.\target\release\rcc.exe chat --root src --allow-read skills.rs --no-save
```

```text
/skills
/skills rust-review
/skill rust-review --ref checklist.md 请读取 skills.rs，检查错误处理和资源限制
```

### 编写自己的技能

用户目录是 Windows `%LOCALAPPDATA%\.rcc\skills` 或其他系统 `$HOME/.rcc/skills`。项目目录为 `<DIR>/.rcc/skills`，只有指定 `--trust-skills DIR` 才参与技能发现。每项放在 `<name>/SKILL.md`，例如 `api-design/SKILL.md`：

```markdown
---
name: api-design
description: 规划 API 参数、错误响应和兼容性验收案例。
---
先列出调用者和输入约束，再给出请求、响应示例及回归案例。
```

```powershell
.\target\release\rcc.exe skills --trust-skills . project:api-design
.\target\release\rcc.exe chat --trust-skills .
```

在聊天中输入 `/skill project:api-design 设计分页接口`。同名时用 `builtin:`、`user:` 或 `project:` 指定来源。`--trust-skills` 和 `--root` 独立；授权技能不会自动提供文件工具。`/clear`、成功切换模型或恢复会话会撤销项目技能信任。`--allow-edit` 模式禁用技能调用。

支持 YAML 头与静态 Markdown 正文。名称须匹配目录，限 1–64 个小写英文字母、数字、连字符，不能首尾或连续使用连字符。描述最多 1024 字符；SKILL.md 至多 32 KiB、头部 8 KiB。`--ref` 只取同一技能的 `references/<name>.md`，最多 8 KiB。每个来源最多扫描 256 个直接条目，跳过损坏的技能，不跟随技能目录内链接，不执行脚本或模板。对话记录保存原始 `/skill` 命令及模型答案，答案可能复述技能内容。详见[技能设计与验收](docs/16-skills.md)。

## 连续对话与恢复

同一模型连续提问复用 Tokio 运行时和 HTTP 客户端。切换模型后重新构建，文件快照仍按每次问题刷新。`RCC_LOG=normal` 为默认值；`quiet` 隐藏普通进度和历史裁剪提示，保留错误、审批和工具输出截断警告；`trace` 在 stderr 记录请求轮数、工具名称及状态。显式 `--trace-tools` 优先于 quiet。诊断不打印模型正文或工具参数。

恢复逐行读取，遇到未以换行符结束的尾行时，只查看或取消不会改写原日志。首次追加完整问答时用同目录临时文件保留有效前缀并写入新记录。检测到日志长度或修改时间变化则停止写入并退出，请检查文件后再恢复。此检查无法保证识别时间戳与长度均相同的外部替换。

交互式 `rcc chat` 在标准输入、输出和错误流均接入支持的终端时自动启用内联编辑，保留系统滚动历史。`rcc chat --plain` 使用原有逐行输入和完整答案输出。终端太窄、重定向或 `TERM=dumb` 时自动降级。

|按键|操作|
|---|---|
|← →、Home、End、Backspace、Delete|按字素移动或删除；长行横向滚动，换行显示为 ↵|
|↑ ↓|浏览本会话已完成的问题，返回末尾恢复草稿|
|Tab|补全 `/` 命令，多个匹配时列出候选|
|F2|切换多行粘贴模式。Windows 请先按 F2，看到 `paste>` 再粘贴；再按 F2 返回，检查后按 Enter 提交|
|Esc / Ctrl+C|输入时清空草稿；增强终端中可取消模型等待、只读批次及确认码输入。写入提交开始后不强制中断|
|Ctrl+D|输入为空时退出|

交互预览按 SSE 文本片段刷新，可能出现工具轮说明。中断前已显示的内容不会撤回，未完成回答不写入会话。状态行显示模型、文件授权模式、当前可携带问答数和服务上报的累计 token；工具进度只显示名称与状态。代码围栏提供基础关键字高亮，Diff 标色。详见[终端设计和验证](docs/13-terminal.md)。

配置好模型环境变量后，在同一工作目录启动。无参数或 `chat` 都进入交互模式。新会话首次成功后显示 `Session: s-...`。

```powershell
.\target\release\rcc.exe
.\target\release\rcc.exe chat --no-save
.\target\release\rcc.exe chat --root src --share-project --history-budget 4096
.\target\release\rcc.exe sessions
.\target\release\rcc.exe --resume
```

`--resume` 选择当前启动目录中最近的有效会话，也可追加列表中的 ID。恢复只允许沿用原模型和服务地址，不能附带文件授权。交互模式的文件参数跟在 `chat` 之后，每个问题重新读取快照。单次 `-p` 不记录聊天。

|命令|行为|
|---|---|
|`/help`、`/exit`|查看帮助或退出。行尾用 `\` 续行，EOF 退出|
|`/history`|查看当前会话成功问答中的用户输入|
|`/doctor`|离线检查本地目录和环境变量|
|`/mcp`、`/mcp list`、`/mcp call demo.echo 你好`|本地 MCP 演示；不发给模型，不写聊天历史。管道模式下该命令的成功或错误状态也参与最终退出码|
|`/skills [NAME]`、`/skill NAME [--ref NAME.md] [任务]`|离线列举或预览；单数命令调用模型|
|`/model`、`/models`|查看当前模型、列出两个协议的本地默认配置；`/model 协议[:模型ID]` 切换|
|`/sessions`、`/resume [ID]`|列出本目录的会话或切换；成功切换后清除文件权限|
|`/clear`|从空白对话开始并清除文件权限，保留原日志|
|`/usage`|显示已上报的 token 合计、缺失用量的请求数、仅按历史预算能放下的完整问答数|
|`/context`|离线查看窗口、输入上限、历史预算、完整问答及摘录数量、上次成功问答的末次请求估算|
|`/compact`、`/compact off`|尝试压缩早期问答，或回到自动模式；不调用模型，不修改日志|

**隐私**：交互模式默认明文保存到 `%LOCALAPPDATA%\.rcc\sessions`（其他系统为 `$HOME/.rcc/sessions`）。记录目录、模型、服务地址、时间、完整问题与最终答案、用量。问答可能包含代码和私密信息。工具结果和授权不单独存入日志；恢复后问答会再次发给模型。`--no-save` 仅保留内存对话，不影响文件修改检查点。日志不自动过期，关闭会话后可手动清理对应 `.jsonl` 和 `.lock`。

单日志上限 16 MiB，内存模式对问答文本与结构大小之和也设置 16 MiB 限制。每会话最多 100,000 对完整问答，达到上限后请 `/clear`。旧版本超出该条数的日志不会被列出，显式恢复会拒绝并保留原文件。OpenAI 交互模式默认请求 `stream_options.include_usage`；兼容服务不支持时，在 PowerShell 设置 `$env:RCC_INCLUDE_USAGE='0'`。没有回传用量的成功请求单独计数。详见[会话记录与验收](docs/11-session.md)。

### 上下文窗口与项目约定

`RCC_CONTEXT_TOKENS` 默认 65536（可设 1024–2000000），请按模型服务的实际窗口调整。预留 1/8 给回答，默认输入估算上限 57344。`--history-budget` 默认 8192，是旧问答在总预算内的额外上限。每次模型请求都重新计算，包含当前问题、项目指令、工具定义、调用参数及结果。ASCII 每 3 字节约 1 token，中文通常每字约 1，四字节字符约 2。此值不是精确分词或账单，也不限制服务端实际输出。

优先保留当前任务；只读工具内容超限时从最旧结果开始缩短，留下 `[tool output truncated]` 和原调用 ID。编辑模式需要完整文件，超限停止请求；遇到 `ContextFull` 请缩小输入或使用实际支持更大窗口的模型。`/context` 的历史预估尚未扣除下一条未知问题与工具；`last_request_estimate` 只在当前进程内记录，恢复前的估算不持久化。

历史较长时自动尝试保留最近两对完整问答和最多 16 对更早问答的开头摘录。`/compact` 可提前启用；空间太小或没有收益时回退到最近完整问答。摘录会遗漏细节，`/history` 与原 JSONL 不变。`/compact off` 恢复自动策略；`/clear`、恢复会话也会重置。

```powershell
$env:RCC_CONTEXT_TOKENS='32768'
.\target\release\rcc.exe chat --history-budget 4096 --root . --trust-rcc
```

**`--trust-rcc` 会将指定根目录的 `RCC.md` 内容发送到模型服务。** 先审阅文件，确认可外发。文件须为非空 UTF-8 普通文件且不超过 16 KiB。只读取根文件，不向上查找；每个新问题重新加载。该选项本身不授权文件工具，不能与 `--allow-edit` 共用。`--share-project` 单独使用时不会注入项目指令，但可将该文件当作普通项目内容读取。详见[上下文设计与验收](docs/14-context.md)。

交互终端高亮 Markdown 标题和围栏代码块；设置 `NO_COLOR` 或重定向输出可保留纯文本。HTTP 错误显示状态码和排查方向，不输出响应体，也不自动重试。

### 可选：共享项目或子目录

```powershell
.\target\release\rcc.exe -p "请用 Glob 找到 Rust 文件，用 Grep 定位 Tool，再读实现并解释调用流程" --root src --share-project --trace-tools
```

**`--share-project` 允许模型在本次运行内搜索和读取指定目录快照，并向服务发送匹配路径、代码行及文件内容。** 该模式与 `--allow-read` 互斥。只在确认目录可以共享后启用，优先选小范围子目录。`.gitignore` 无法排除所有敏感信息。`--trace-tools` 在 stderr 显示工具名及结果状态，不打印参数和内容。项目授权不持久化。

本地命令和项目模式使用相同扫描规则：读取目录内分层 `.gitignore`，跳过点文件、链接、常见构建目录、部分密钥文件及大于 64 KiB 的文件。支持 UTF-8、带 BOM 的 UTF-16 LE/BE，忽略无法解码或含 NUL 的内容。上限 10,000 个文件、16 MiB 解码文本、50,000 个遍历项、64 层目录；超限请缩小根目录。详细规则见[搜索记录](docs/09-search.md)。

每次最多 8 次请求，每次默认 90 秒（`RCC_TIMEOUT_SECONDS` 可设 1–600）、4 MiB、16 个工具调用，同时最多 4 个只读工具。最后一次请求提出的写操作不会进入审批。此前若已批准修改而模型任务随后失败，stderr 会提示 `Partial completion`，重试前请先检查文件和检查点。模型任务的 `--share-project` 初始化扫描和只读搜索可协作取消（Ctrl+C，增强终端也支持 ESC）。单次文件读取、正则匹配和提交期间不保证立即中断。

退出码：0 成功、2 配置或授权错误、3 协议错误（含空回答）、4 预算或输出超限、5 网络或服务错误、130 取消。**兼容性变化**：管道输入的 chat 在 EOF 或 `/exit` 时返回最后一次模型任务的状态；失败后成功重试返回 0。仅交互命令的错误不计入模型状态。`-p` 仍按单次任务返回。逐行输入上限 64 KiB，增强编辑器超限提示后第一次 Enter 只确认提示，需复核后再提交。

## 修改与恢复单个文件

管道确认必须精确输入六位数字后接 LF 或 CRLF，多余空格或制表符会被拒绝。检查点兼容旧版缺失的 `operation`，显式 `null` 无效。详见[审批与恢复](docs/review/22-approval.md)。

本地命令默认只向 stderr 输出统一差异。加 `--apply` 后再检查差异，输入当次显示的六位数字并回车才会写盘；直接回车或输入 `no` 拒绝。示例假设 `notes.txt` 已有一处 `旧标题`：

```powershell
.\target\release\rcc.exe edit notes.txt --root . '旧标题' '新标题'
.\target\release\rcc.exe edit notes.txt --root . '旧标题' '新标题' --apply
.\target\release\rcc.exe write draft.txt --root . '第一版'
```

Edit 精确匹配且要求唯一，`--all` 允许从左到右替换全部非重叠命中。Write 只新建，不覆盖。路径使用 `/`，父目录须存在；不接受点开头的路径段、链接、二进制或超过 64 KiB 的文件。仅支持 UTF-8 编辑；保留已有 BOM 与统一的 LF/CRLF，拒绝混合换行。命令行参数可能留在终端历史中，避免输入秘密。

成功写入后保留 stderr 的 `Checkpoint: rcc-...` 编号。可在另一个进程预览或批准恢复，必须使用原目录、原相对路径，且当前字节仍等于当时的写入结果。**恢复新建文件会删除该文件**，恢复操作本身不会再建检查点。

```powershell
$id = Read-Host '输入 Checkpoint 编号'
.\target\release\rcc.exe restore notes.txt --root . $id
.\target\release\rcc.exe restore notes.txt --root . $id --apply
```

模型模式只授权一个确切文件，不能与 `--share-project` 或 `--allow-read` 混用。已有文件必须先由模型 Read 再提出 Edit；目标不存在时只开放 Write。每次修改独立审批，不支持自动通过。模型可看到授权内容，最终以本地 `Applied` 及文件状态为准。审批时直接回车拒绝；支持原始键盘事件的终端也可按 ESC 或 Ctrl+C 取消该轮。管道审批仍读取整行，EOF 拒绝。

```powershell
.\target\release\rcc.exe -p '请先读 notes.txt，把旧标题改成新标题' --root . --allow-edit notes.txt
```

检查点以明文保存修改前后内容，位于 Windows `%LOCALAPPDATA%\.rcc\checkpoints` 或其他系统 `$HOME/.rcc/checkpoints`，不自动过期。新记录会核对操作类型和前后内容；旧记录必须显式包含 `before`。请保护此目录；清理后相应恢复功能失效。使用同一用户状态目录的新版 RCC 进程在提交阶段共享 `.rcc/commit.lock`，锁忙时拒绝本次提交，需重新预览。锁文件可保留，不要在程序运行时删除。仅在可信且稳定的目录使用，避免其他程序同时修改。外部编辑器不参与这把锁，最终内容检查与文件替换之间仍有竞争窗口，不保证完整保留 ACL、扩展属性或硬链接关系。详见[第二批审查](docs/review/09-file-commit.md)。

## 回归测试

`python scripts/coverage.py` 生成 `target/coverage/totals.json`，行覆盖率低于 85% 时以非零退出码结束。`RCC_MIN_LINES` 可指定 0–100 的阈值。Windows 使用 `python scripts/bench_windows.py` 对 Release 程序做独立进程启动与临时长日志基准。测量方法、Java 对照及遗留问题见[可靠性复核](docs/17-reliability.md)。

安装 Rust stable（含 rustfmt、clippy）及 Python 3.12，运行 `python scripts/verify.py` 可统一执行检查和两种构建的回归。可选覆盖率：先运行 `rustup component add llvm-tools-preview`，再执行 `python scripts/coverage.py`。Windows x64 候选包：`python scripts/package.py`，产物位于 `target/dist/`。解压后直接运行 `rcc.exe demo`。详见[质量与发布记录](docs/12-quality.md)。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/network.py -v
python tests/mcp.py -v
python tests/providers.py -v
python tests/skills.py -v
python tests/search.py -v
python tests/edit.py -v
python tests/session.py -v
```

Python 3 标准库测试默认调用 debug 程序。网络测试在回环地址启动模拟服务；设置 `RCC_TEST_RELEASE=1` 可改测 release 程序。Windows 取消用例会启动独立控制台。无需真实 API Key。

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
