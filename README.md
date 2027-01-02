<!-- HERO -->
<p align="center">
  <img src="assets/banner.svg" alt="rClaudeCode" width="100%" />
</p>

<div align="center">

### 🦀 rClaudeCode（rcc）— 纯 Rust 终端 AI 编程助手

> 以 [j-claude-code](https://gitee.com/qixianchuan/j-claude-code) 的行为和回归案例为参考、独立编写：在本地仓库里跑 **「模型 → 工具 → 结果」** 的多轮循环，读代码、搜索、精确改单个文件，或经确认执行一条前台命令，带请求预算、审批与检查点。

![Rust](https://img.shields.io/badge/Rust-2024%20edition-de6b2e?style=flat-square&logo=rust&logoColor=white)
![Cargo](https://img.shields.io/badge/Cargo-1.101-f59e0b?style=flat-square&logo=rust&logoColor=white)
![Tests](https://img.shields.io/badge/Tests-440%20green-10B981?style=flat-square&logo=rust&logoColor=white)
![Coverage](https://img.shields.io/badge/LLVM%20line-93.60%25-10B981?style=flat-square)
![Version](https://img.shields.io/badge/Version-0.3.61-f59e0b?style=flat-square)
![Platform](https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20Linux%2FmacOS%20CI-0078D4?style=flat-square)
![License](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue?style=flat-square)

[English](README.en.md) · [⚡ 三步上手](#-三步上手) · [🧭 能力一览](#-能力一览) · [📊 数字速览](#-数字速览) · [📖 完整文档](#完整文档) · [🔍 模块地图](docs/19b-module-map.md)

</div>

## ⚡ 三步上手

前置：**Rust stable（2024 edition）**，首次构建需联网获取 `Cargo.lock` 指定的依赖；跑回归另需 Python 3.12。

```bash
# 1. 构建并跑离线演示（无需密钥，预期正文：蓝色）
cargo build --locked --release
./target/release/rcc demo                 # Windows: .\target\release\rcc.exe demo

# 2. 设置所选协议的密钥（OpenAI / Anthropic 二选一）
export OPENAI_API_KEY=sk-xxx
export OPENAI_MODEL=gpt-4o-mini
export RCC_PROVIDER=openai                # 或 anthropic

# 3. 启动交互对话
./target/release/rcc chat
```

> 用本仓库开发机上的独立工具链时，先在当前 PowerShell 会话设置 `RUSTUP_HOME` / `CARGO_HOME`；完整环境变量、参数与边界见[📖 完整文档](#完整文档)。

## 🧭 能力一览

| 模块 | 能做什么 |
|---|---|
| 🤖 **自主 Agent 循环** | 最多 8 轮「模型 → 整批校验 → 工具 → 结果」；只读工具最多 4 个并行、按原序回填；Ctrl+C / ESC 协作取消；退出码 0/2/3/4/5/130 |
| 🧩 **工具与文件** | 8 个工具（`Read` / `Glob` / `Grep` / `Edit` / `Write` / `Shell`，及可选 `Subagent`、`Skill`）· `.gitignore` 过滤快照（并行扫描）· 修改先预览 → 六位确认码 → 检查点 → `restore` · Shell 经确认后前台执行（可选 `--sandbox`：Windows Job Object + Low 完整性写隔离 / Linux Landlock），超时/取消/超 4 MiB 合并输出终止进程树 · `--rules FILE` 参数级 allow/deny 与 Glob/Grep 实际文件路径过滤 |
| 🔌 **双协议** | OpenAI Chat Completions 与 Anthropic Messages SSE · `models` / `/model` 本地切换（成功切换会新开会话并清空权限） |
| 💬 **交互终端** | 内联编辑（字素移动 · 历史 · Tab 补全 · F2 多行粘贴，超限整笔回滚）· SSE 流式预览与基础高亮 · JSONL 会话与 `--resume [ID|PATH]`（`/save PATH` 另存快照） |
| 🧠 **上下文预算** | `RCC_CONTEXT_TOKENS`（默认 65536）与 `--history-budget`（默认 8192）· 三级级联压缩：旧工具输出截短 → 结构化本地摘录（7 字段模板，不调模型；完整 Q 时省略重复 `Objective`，长 Q 截断时保留短 `Objective`）→ opt-in `/compact model` 模型摘要（无工具一次调用，支持增量合并与显式刷新，失败自动回退/保留旧摘要；`/context` 显示 `summary_pairs/summary_tokens/summary_used`）· `/context` 显示预算百分比与 60%/80% 提示 · 根目录 `RCC.md`（`--root DIR` 自动加载，`RCC_NO_RCC=1` 关闭） |
| 🧰 **技能与 MCP** | 内置 / 用户 / 项目 `.rcc/skills`（系统提示注入名字 + 描述索引，`Skill` 工具按名加载正文；项目需 `--trust-skills`；显式 `/skill` 保留）· `rmcp 3.17.1`：CLI `rcc mcp` 支持 `memory`/`stdio`，Agent `--mcp-config FILE` 动态注册 stdio 工具（`mcp__server__tool`，逐次六位审批，结果 ≤16 KiB，超时/取消发远端取消通知；增强终端握手/列表/调用响应 ESC） |
| 🪝 **项目 Hooks** | `.rcc/hooks.json`（需 `--trust-hooks DIR`）· `PreToolUse` 阻断/失败关闭（整批不执行）· `PostToolUse` 仅告警 · `Stop` 可注入 meta 让模型继续 · `UserPromptSubmit` 模型请求前失败关闭（拒绝时不请求、`-p` 退出 2、chat 继续）· 单 hook 默认 5 s 超时（可选问题内共享总预算 `total_timeout_ms`）· 每流 32 KiB、合并 4 MiB · `PreToolUse` 可带 `updated_input` 改写参数（多个匹配改写按前一步规范化输入链式传给后续 hook，中间非法立即阻断且后续 hook 不再运行） |
| 🕊️ **只读子代理** | `Subagent`（需 `--allow-subagent` + `--share-project`/`--allow-read`）· 独立上下文 4 轮内层 `try_run` · 共享父只读文件快照 · 摘要 ≤8 KiB · 不开放写/Shell/递归 · 可选 `description` 标签（≤120 字符）仅在 Ask 审批预览显示 |
| ✅ **质量纪律** | 440 项测试（Rust 164 单测 + 11 离线集成 + 265 Python）· LLVM 行覆盖 93.60% · ConPTY 冒烟 / 1000 轮 soak / 定向变异 / Windows 打包脚本 |

## 📊 数字速览

| 当前版本 | 测试（Rust 175 + Python 265） | 内置工具 / 斜杠命令 | 模型协议 | LLVM 行覆盖 | Windows release exe |
|---|---|---|---|---|---|
| `0.3.61` | `440` | `8` / `17` | `2` | `93.60%` | `10.33 MiB` |

> 文档先行、学习驱动：[学习笔记](docs/01-learning.md) · [模块地图](docs/19b-module-map.md) · [审查索引](docs/review/00-index.md) · [未结项 OPEN-ITEMS](docs/OPEN-ITEMS.md) · [质量约定](docs/QUALITY.md)

---

<a name="完整文档"></a>
<details>
<summary>📖 完整文档（功能一览、快速开始、安装与构建、使用方法、核心功能、配置参考、架构概览、文档导航、路线图）</summary>

# rClaudeCode — 终端 AI 编程助手（Rust）

用 Rust 独立开发的**终端 AI 编程助手**：以 [j-claude-code](https://gitee.com/qixianchuan/j-claude-code) 的行为和回归案例为参考，在本地验证一轮完整的模型与工具交互。**不读写 Java 版的会话、配置或凭据。**

> **项目状态**：`0.3.61` · 440 项测试（Rust 164 单测 + 11 离线集成 + 265 Python）· LLVM 行覆盖 93.60%（11824/12633）· Windows x86_64 MSVC 本机验收 + GitHub Actions Linux/macOS CI 通过（`0.3.30` run `53061354542`，Ubuntu 覆盖率 8663/9378 = 92.38%）· 真实模型（第三方中转（One-API 兼容）端点 `gpt-6-astra`）最近记录为 `0.3.27` 的 **11/11**（R1–R11，含首次实跑的 R9/R10/R11；`0.3.2` 曾 8/8）；`0.3.33` 起 Anthropic 协议经同类第三方中转端点亦 11/11。真实模型验收受外部条件阻塞（HTTP 429/403），凭据与采购信息不入库。
> 这是一个**文档先行、学习驱动**的项目：验收见[验收案例](docs/03-acceptance.md)与 [SRS](docs/05-srs.md)，设计见 [ADR](docs/06-adr.md)，逐阶段记录见 [08-rounds](docs/08-rounds.md)…[18-mcp](docs/18-mcp.md)，源码模块地图见 [19b-module-map](docs/19b-module-map.md)。

## 功能一览

| 类别 | 能力 |
|---|---|
| **交互** | `rcc chat` 交互循环 · 内联终端编辑（字素移动 / 历史 / Tab 补全 / F2 多行粘贴，超限整笔回滚）· SSE 流式预览 · 状态行 · `--plain` 逐行回退 |
| **斜杠命令** | 17 条：`/help` `/history` `/usage` `/sessions` `/resume` `/save` `/export` `/clear` `/exit` `/doctor` `/context` `/compact` `/model` `/models` `/mcp` `/skills` `/skill` |
| **文件与搜索** | 8 个工具（`Read` `Glob` `Grep` `Edit` `Write` `Shell`，及可选 `Subagent`、`Skill`）· `.gitignore` 过滤快照（`WalkBuilder::build_parallel()` 并行扫描，同 corpus 实测 4.13–4.55×）· 只读工具与 `Skill` 4 路并行 · 写操作 / Shell / Subagent 单调用轮 |
| **模型协议** | OpenAI Chat Completions · Anthropic Messages · 双协议 SSE 严格校验 · `RCC_PROVIDER` / `/model` 切换（成功会新开会话并清权限） |
| **上下文** | `RCC_CONTEXT_TOKENS` 预算 · 旧工具输出截短 · 结构化本地历史摘录（7 字段模板，不调模型；完整 Q 时省略重复 `Objective`）· 显式 `/compact model` opt-in 模型摘要（无工具一次调用，支持增量合并与 `/compact model refresh` 显式刷新，失败保留旧摘要/回退本地模板；`/context` 显示 `summary_pairs/summary_tokens/summary_used`）· `/context` 预算百分比与 60%/80% 提示 · `--history-budget` · `RCC.md`（`--root DIR` 自动加载，`RCC_NO_RCC=1` 关闭） |
| **安全与权限** | 默认不授权文件 · `--allow-read`（≤8 文件 × 64 KiB）· `--share-project` 快照 · `--allow-edit` 单文件 · `--allow-shell` 单条前台命令（需 `--root`，与文件模式互斥；可选 `--sandbox`：Windows Job Object 资源隔离 + Low 完整性写隔离，或 Linux Landlock 写隔离；临时目录指进 root）· 六位确认码（确认码加 `!` 在当前问题内记住同一允许调用）· Allow/Ask/Deny 判定内核（deny > ask > allow，默认拒绝；同工具同目标连续 3 次拒绝后直接拒绝并提示停止重试）· `--rules FILE` 参数级 glob 规则（Deny 优先、不越过 CLI 授权下限；Glob/Grep 按实际候选路径过滤）· `--trust-rules DIR` 显式信任项目 `.rcc/rules.json`（`--root` 下另有 deny-only 自动发现）· 用户级 `~/.rcc/rules.json` 自动加载 · `--rules-audit FILE` 权限审计 JSONL（写失败闭合；`denied` 结果附 `reason` 六分类）· 提交锁 · 检查点与 `restore` |
| **技能与 MCP** | 内置 / 用户 / 项目 `.rcc/skills`（模型可见名字 + 描述索引，`Skill` 工具按调用展开正文；保留显式 `/skill`）· 进程内 MCP 演示（`rmcp 3.17.1`）· `examples/mcp-memory.json` |
| **MCP stdio** | `rcc mcp --config FILE` 支持 `stdio` 传输 · `--mcp-config FILE` 在 Agent 中动态注册 `mcp__server__tool` · 每次调用六位确认 · 结果 ≤16 KiB · `timeout_ms` 超时/取消向远端发 `notifications/cancelled` · 增强终端握手/列表/调用响应 ESC |
| **项目 Hooks** | `--trust-hooks DIR` 加载 `DIR/.rcc/hooks.json` · `PreToolUse` 阻断/失败关闭（整批不执行）· allow 可带 `updated_input` 改写参数并重新走权限检查（多个改写按前一步规范化输入链式传给后续 hook；中间非法立即失败闭合、后续 hook 不再运行，整批阻断）· `PostToolUse` 仅告警 · `Stop` 阻断后注入 meta 消息继续 · `UserPromptSubmit` 在模型请求前失败关闭（只放行/拒绝，block/错误时不请求模型，`-p` 退出 2、chat 提示后继续） · stdin 事件 JSON ≤16 KiB（env 仍截断 1024 字符）· 单 hook `timeout_ms` 100..30000（默认 5 s）· 可选问题内共享总预算 `total_timeout_ms` 100..300000（同一问题内跨全部 hook 事件与同批调用共享，仅计 hook 运行时长） · 每流 32 KiB、合并读取上限 4 MiB（超限终止进程树并失败） |
| **只读子代理** | `--allow-subagent` 开启 `Subagent`（默认关闭，需 `--share-project` 或 `--allow-read`，与 `--allow-edit`/`--allow-shell` 互斥）· 独立上下文 4 轮内层 `try_run` · 同父只读文件快照 · 摘要 ≤8 KiB · 不开放写/Shell/递归 · 可选 `description` 标签仅在 Ask 审批预览显示（不参与规则匹配或子代理上下文） |
| **质量与演进** | 440 项测试 · LLVM 行覆盖 93.60% · ConPTY 冒烟 / 1000 轮 soak / 定向变异 / Windows 打包 · 三批 Code Review（CR-001～CR-015）、Shell v0（26 号）、权限判定内核（27 号）、上下文模板（28 号）、会话元数据（29 号）、Hooks v0（30 号）、只读子代理（31 号）、MCP stdio（32 号）、权限规则文件（33 号）、搜索路径过滤（34 号）、项目规则信任（35 号）、Hooks stdin/超时（36 号）、用户规则（37 号）、会话保存降级（38 号）、权限审计日志（39 号）、输入改写（40 号）、子代理用量（41 号）、链总预算（42 号）、会话保存重试（43 号）、压缩摘录保真（44 号）、工具描述能力化（45 号）、`RCC.md` 默认注入（46 号）、Skills 模型可发现（47 号）、搜索并行化（48 号）、级联压缩（49 号）、摘要增量合并（50 号）、摘要刷新（51 号）、检查点原子发布（52 号）、会话导出（53 号）、会话清理（54 号）、MCP stderr 采集（55 号）、会话清理 CLI（56 号）、用户规则禁用开关（57 号）、结果审计（58 号）、导出流式写出（59 号）、规则命中来源审计（60 号）、清理 dry-run（61 号）、交互清理 dry-run（62 号）、审计轮转/锁（63 号）、审批方式细分（64 号）、MCP stderr 前尾保留（65 号）、MCP stderr 超时/取消诊断（66 号）、Hook payload 截断标记（67 号）与 Read deny 过滤搜索（68 号）、GitHub Actions 跨平台验证（69 号）、REL-01 真实模型验收重跑（70 号）、Shell 沙箱第一批（71 号）、低完整性写隔离（72 号）与 Linux 沙箱临时目录（73 号）复核、文档轮 2（74 号）、Windows 控制台窗口（75 号）及 76–107 号的逐批复核；未结项见 [OPEN-ITEMS.md](docs/OPEN-ITEMS.md) |

---

## 目录

- [功能一览](#功能一览)
- [快速开始](#快速开始)
- [安装与构建](#安装与构建)
- [使用方法](#使用方法)
  - [交互模式](#交互模式)
  - [单次模式与管道](#单次模式与管道)
  - [斜杠命令](#斜杠命令)
  - [文件授权与审批](#文件授权与审批)
  - [模型切换](#模型切换)
  - [MCP：stdio 与内存演示](#mcpstdio-与内存演示)
- [核心功能](#核心功能)
  - [8 个工具](#8-个工具)
  - [快照与本地搜索](#快照与本地搜索)
  - [上下文预算与压缩（三级级联）](#上下文预算与压缩三级级联)
  - [会话与恢复](#会话与恢复)
  - [编辑、审批与检查点](#编辑审批与检查点)
  - [技能](#技能)
  - [项目 Hooks（v0.3）](#项目-hooksv03)
  - [只读同步子代理（v0）](#只读同步子代理v0)
  - [终端内联编辑与流式预览](#终端内联编辑与流式预览)
  - [MCP 进程与 stdio 协议](#mcp-进程与-stdio-协议)
- [已知限制](#已知限制)
- [配置参考](#配置参考)
  - [环境变量](#环境变量)
  - [目录与文件](#目录与文件)
  - [退出码](#退出码)
- [架构概览](#架构概览)
- [文档导航](#文档导航)
- [路线图](#路线图)
- [许可](#许可)

---

## 快速开始

### 前置要求

- **Rust stable**（2024 edition；依赖要求 ≥1.88，本机实测 1.101.0；含 `rustfmt`、`clippy`）
- **Python 3.12+**（仅回归测试与打包脚本需要，纯运行程序不需要）
- 首次 `cargo build` 需要联网下载 `Cargo.lock` 指定的依赖

### 三步上手

```bash
# 1. 构建
cargo build --locked --release

# 2. 离线演示（无需密钥，预期正文：蓝色）
./target/release/rcc demo                 # Windows: .\target\release\rcc.exe demo

# 3. 设置 API Key（OpenAI / Anthropic 二选一）并启动对话
export OPENAI_API_KEY=sk-xxx
export OPENAI_MODEL=gpt-4o-mini
export RCC_PROVIDER=openai                # 或 anthropic
./target/release/rcc chat
```

### 快速示例

```bash
# 离线演示与本地搜索（不联网，无需密钥）
./target/release/rcc demo
./target/release/rcc glob '**/*.rs' --root .
./target/release/rcc grep '^pub trait Tool' --root src

# 单次询问
./target/release/rcc -p "解释 Rust 中的所有权"
./target/release/rcc -p "请读取 Cargo.toml 并列出依赖" --root . --allow-read Cargo.toml

# 交互对话（项目快照只读）
./target/release/rcc chat --root src --share-project --history-budget 4096

# Shell：经六位确认码后在 root 前台执行一条命令（默认无沙箱；加 --sandbox 启用 OS 沙箱；不能与文件模式混用）
./target/release/rcc -p "运行测试并总结失败原因" --root . --allow-shell
./target/release/rcc -p "运行测试并总结失败原因" --root . --allow-shell --sandbox
./target/release/rcc chat --root . --allow-shell

# 会话列表 / 恢复最近会话
./target/release/rcc sessions
./target/release/rcc sessions prune 5   # 保留最近 5 个，非交互清理当前目录旧会话
./target/release/rcc sessions prune 5 --dry-run   # 只报告将清理的数量，不删除
./target/release/rcc --resume

# MCP 离线演示
./target/release/rcc mcp status
./target/release/rcc mcp list
```

---

## 安装与构建

### 从源码构建

```bash
git clone https://github.com/qixianchuan/r-claude-code.git
cd r-claude-code

cargo build --locked --release   # 产物 target/release/rcc（Windows 为 rcc.exe）
cargo test --locked              # Rust 单测 163 + 离线集成 11（Windows 专属用例在 Linux/macOS 跳过）
```

`rcc --version` 输出 `rcc 0.3.61`；`rcc demo` 输出 `蓝色`。

如果使用本项目开发机上的独立工具链（常规 Rust 安装跳过），在 PowerShell 会话先执行：

```powershell
$env:RUSTUP_HOME = "$env:LOCALAPPDATA\rcc-dev\rustup"
$env:CARGO_HOME = "$env:LOCALAPPDATA\rcc-dev\cargo"
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
```

### 回归测试与质量脚本

安装 Rust stable（含 rustfmt、clippy）及 Python 3.12 后，`python scripts/verify.py` 统一跑：`cargo fmt --check` → `cargo clippy --locked --all-targets -- -D warnings` → `cargo test --locked` → Debug 与 Release 两次构建及 Python 全部套件（12 个文件、254 项）。

`0.3.26` 起 GitHub Actions 在 `ubuntu-latest` / `macos-latest` 上运行同一 `scripts/verify.py`，Ubuntu 额外跑 `scripts/coverage.py`；CI 不跑真实模型、PTY、soak、打包与变异脚本。详见 [67 · GitHub Actions 跨平台验证基座](docs/67-github-actions-matrix.md)。

Actions 历史里个别 run 的 `verify (macos-latest)` 显示 **Cancelled**，注解为 `The job was not acquired by Runner of type hosted even after multiple attempts`：这是 GitHub 托管 macOS（arm64）runner 容量不足，job 排队约 15 分钟后从未启动就被取消，没有任何步骤执行——它不是测试失败，也不代表 macOS 上的结论；对该 run 选 **Re-run failed jobs** 即可。文档提交 `73e5cfd`（run `53004100764`）与 `e0ad340`（run `53062650117`）就是这样，二者的代码分别与两平台通过的 `7e7a77f`（run `53003345666`）、`af66419`（run `53061354542`）相同。

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/edit.py -v
python tests/hooks.py -v
python tests/mcp.py -v
python tests/mcp_stdio.py -v
python tests/network.py -v
python tests/providers.py -v
python tests/rules.py -v
python tests/search.py -v
python tests/session.py -v
python tests/shell.py -v
python tests/skills.py -v
python tests/subagent.py -v
```

Python 3 标准库测试默认调用 debug 程序；`RCC_TEST_RELEASE=1` 可改测 release 程序。网络测试在回环地址启动模拟服务，Windows 取消用例会启动独立控制台；**无需真实 API Key**。

- **覆盖率**：`python scripts/coverage.py` 生成 `target/coverage/totals.json`，行覆盖率低于 85% 时非零退出（`RCC_MIN_LINES` 可设 0–100）；安装 `llvm-tools-preview` 后可用。设 `RCC_COVERAGE_PTY=1` 可把 ConPTY 交互脚本计入 LLVM 覆盖。
- **伪终端冒烟**：Windows 安装 `pywinpty` 后 `python scripts/pty_smoke.py`（`RCC_TEST_RELEASE=1` 复测 release）。
- **Windows 基准 / 驻留**：`python scripts/bench_windows.py`、`python scripts/soak.py`（soak 需 psutil）。
- **变异测试**：`python scripts/review_mutants.py baseline|current`（需 cargo-mutants；见 [review/15](docs/review/15-mutation.md)、[review/24](docs/review/24-release.md)）。
- **打包**：`python scripts/package.py` 在 `target/dist/` 生成 `rcc-<版本>-windows-x64.zip` 与同名 `.sha256`；解压后直接运行 `rcc.exe demo`。

---

## 使用方法

### 交互模式

配置好模型环境变量后，在同一工作目录启动。无参数或 `chat` 都进入交互模式；新会话首次成功后显示 `Session: s-...`。首参数必须是 `chat` / `--resume` / `sessions` / `--no-save` / `--plain` 之一或为空，否则按子命令解析（例如 `rcc --root .` 会打印 USAGE 并退出码 2）。

```bash
./target/release/rcc.exe
./target/release/rcc.exe chat --no-save
./target/release/rcc.exe chat --root src --share-project --history-budget 4096
./target/release/rcc.exe chat --trust-skills .
./target/release/rcc.exe chat --resume
```

`rcc chat` 在标准输入、输出和错误流均接入支持的终端时自动启用内联编辑（保留系统滚动历史）；`--plain` 使用逐行输入与完整答案输出。终端太窄、重定向或 `TERM=dumb` 时自动降级。

| 按键 | 操作 |
|---|---|
| ← →、Home、End、Backspace、Delete | 按字素移动或删除；长行横向滚动，换行显示为 ↵ |
| ↑ ↓ | 浏览本会话已完成的问题，返回末尾恢复草稿 |
| Tab | 补全 `/` 命令，多个匹配时列出候选 |
| F2 | 切换多行粘贴模式。Windows 请先按 F2，看到 `paste>` 再粘贴；再按 F2 返回，检查后按 Enter 提交 |
| Esc / Ctrl+C | 输入时清空草稿；增强终端中可取消模型等待、只读批次、Shell 执行及确认码输入。写入提交开始后不强制中断 |
| Ctrl+D | 输入为空时退出 |

交互预览按 SSE 文本片段刷新，可能出现工具轮说明。中断前已显示的内容不会撤回，未完成回答不写入会话。状态行显示模型、文件授权模式、当前可携带问答数和服务上报的累计 token；工具进度只显示名称与状态。代码围栏提供基础关键字高亮，Diff 标色。`NO_COLOR` 或重定向输出保留纯文本。详见[终端设计和验证](docs/13-terminal.md)。

### 单次模式与管道

- `rcc -p "任务"`：单次模型任务；不记录聊天；答案在完整校验后一次打印到 stdout；诊断走 stderr。
- 管道输入 `chat`（非 TTY）：逐行读问题；EOF 或 `/exit` 退出；在 EOF 或 `/exit` 时返回最后一次模型任务的状态（失败后成功重试返回 0）；仅交互命令的错误不计入模型状态。
- 每次模型任务（`-p` 或 chat 的每一问）最多 8 次模型请求，每次默认 90 秒（`RCC_TIMEOUT_SECONDS` 可设 1–600）、响应上限 4 MiB、每轮最多 16 个工具调用、同时最多 4 个只读工具。
- 逐行输入上限 64 KiB；增强编辑器超限时先提示，第一次 Enter 仅确认提示，复核后再提交。
- 退出码见[退出码](#退出码)；错误诊断只写入 stderr。

### 斜杠命令

| 命令 | 行为 |
|---|---|
| `/help`、`/exit` | 查看帮助或退出。行尾用 `\` 续行，EOF 退出 |
| `/history` | 查看当前会话成功问答中的用户输入 |
| `/usage` | 显示已上报的 token 合计、缺失用量的请求数、仅按历史预算能放下的完整问答数 |
| `/sessions`、`/resume [ID|PATH]` | 列出本目录的会话或按 ID/快照路径切换；成功切换后清除文件权限 |
| `/sessions prune KEEP [--dry-run] [--older-than DAYS]` / `rcc sessions prune KEEP [--dry-run] [--older-than DAYS]` | 手动清理当前目录旧会话：最近优先保留 `KEEP` 个（0..=100000），当前会话始终保留（CLI 无当前会话）；待删会话先 `try_lock`，忙碌跳过并计入 `skipped busy`；被删会话的 `<id>.lock` 侧车一并删除，真实清理末尾回收没有日志的合法 id 侧车；不删检查点/其它目录；输出 `Removed N sessions (kept K, skipped S busy)`；`--dry-run` 只输出 `Would remove N sessions (kept K, skipped S busy)` 且不删除任何文件；可选 `--older-than DAYS`（1..=36500，与 `--dry-run` 在 KEEP 后任意顺序）只删最后一条问答记录早于 `now - DAYS × 86_400_000` 毫秒的候选（恰好等于 cutoff 或未来时间保留），仍先保留最新 KEEP 与当前会话；缺参/非数字/超上限/非法 DAYS/重复或未知选项打印用法且不删除；CLI 用法错误退出码 2 |
| `/clear` | 从空白对话开始并清除文件权限与 `--root`（因此后续不再自动注入 `RCC.md`），保留原日志 |
| `/save` | 会话因存储失败降级为内存后，重试写回磁盘：首次创建失败则新建日志写入全部内存问答，续写失败则对原日志追加未落盘问答；成功恢复常规落盘，失败保持降级继续交互；不改变退出码。非降级会话或 `--no-save` 只打印提示。`/save PATH` 把当前问答另存为新的 JSONL 快照：同父目录临时文件 + `sync_all` + `persist_noclobber`，目标已存在 `Save destination already exists`，不自动建父目录，空会话 `No pairs to save`，`--no-save` 拒绝；降级会话也可另存救援；成功行写 stdout 并提示用 `rcc --resume PATH` 恢复；快照不进 `/sessions`、不被 `prune` 清理 |
| `/export PATH` | 把当前内存中的全部问答以固定 Markdown 流式导出到**新文件**（`BufWriter` 分段写；`create_new`，目标已存在/链接则 `Export destination already exists`，不自动建父目录）；路径支持空格，空路径提示 `Usage: /export PATH`；不修改原 JSONL、降级状态或触发模型请求，`--no-save` 会话头为 `Session: (new)` |
| `/doctor` | 离线检查本地目录、环境变量与 `RCC.md` 状态（`rcc_md=loaded source=... bytes=...` / `disabled` / `absent` / `invalid: ...`） |
| `/context` | 离线查看窗口、输入上限、历史预算、完整问答及摘录数量、上次成功问答的末次请求估算、预算百分比 `context_percent` 与 60%/80% 提示 `context_hint`；启用模型摘要时追加 `summary_pairs`（覆盖旧 pair 数）、`summary_tokens`（摘要估算 token）与 `summary_used`（本次预览是否实际选中模型摘要） |
| `/compact`、`/compact off` | 尝试把早期问答压成固定结构本地模板（Details / Completed / Active / Blocked / Next Move / Relevant Files；第一条 `Q` 完整时省略重复的 `Objective`，长 `Q` 被截断时保留短 `Objective`），或回到自动模式；不调用模型，不修改日志；Details 段的用户原话优先逐字保留（≤256 估算 token），答案仍按预算截断；极小预算放不下时回退旧 cap 摘录 |
| `/compact model` | 显式 opt-in 模型摘要：对最近两对之前的旧前缀发起一次**不带工具**的模型请求，生成七字段纯文本摘要并缓存到当前会话（`/context` 显示 `mode=compact+model`）；已有摘要且又有新 pair 进入旧前缀时做增量合并（`Previous summary` + 新增旧 pair），成功后推进覆盖范围并打印 `Model summary updated`；连续无新 pair 时不重复调模型；首次失败、无 key、空/无效响应、超时或 Ctrl+C 回退本地模板模式并继续交互，合并失败则保留上一份摘要；`/compact model refresh` 显式重新生成摘要（不带 `Previous summary`，成功打印 `Model summary refreshed`，失败保留旧摘要/首次失败回退本地模板，无旧 pair 时不调用）；摘要用量记入下一次 Pair 的 `Usage`；`/clear`、`/model`、`/resume`、`/compact`、`/compact off` 清除缓存；不修改 JSONL |
| `/model`、`/models` | 查看当前模型、列出两个协议的本地默认配置；`/model 协议[:模型ID]` 切换 |
| `/mcp [status \| list \| schema openai\|anthropic \| call SERVER.TOOL TEXT]` | 本地 MCP 演示；不发给模型，不写聊天历史；管道模式下该命令状态参与最终退出码 |
| `/skills [NAME]`、`/skill NAME [--ref NAME.md] [任务]` | 离线列举或预览；单数命令把技能正文发给模型 |

`/model` 切换成功会另开会话并清除文件权限与 `--root`（因此自动 `RCC.md` 注入也停止）；使用 `--no-save` 时旧对话从内存移除。切换前只校验本地配置，失败保持原状态。需要接续旧会话时，先选择原协议、模型和地址，再用 `/resume ID|PATH`。

### 文件授权与审批

默认不向模型提供任何文件工具。可选授权方式（互斥与组合关系由 `permissions.rs` 校验）：

| 参数 | 范围 | 说明 |
|---|---|---|
| `--root DIR --allow-read FILE` | 逐文件只读，可重复最多 8 个 | 仅 UTF-8 普通文件、每个 ≤64 KiB；启动时读快照；拒绝父路径、链接、Windows 重解析点 |
| `--root DIR --share-project` | 整目录只读快照 | 与 `--allow-read` 互斥；发送路径、匹配行与文件内容；`--trace-tools` 只显示工具名与状态 |
| `--root DIR --allow-edit FILE` | 单个文件修改 | 不能与 `--share-project` / `--allow-read` 混用；已有文件必须先 Read，才可 Edit；不存在时只开放 Write |
| `--root DIR`（项目约定 `RCC.md`） | 自动项目偏好 | 根目录存在 `RCC.md`（1..16384 字节、UTF-8 普通非链接/重解析文件）时自动作为项目偏好发送；`RCC_NO_RCC=1` 关闭；可与 `--allow-edit` 同用；`--trust-rcc` 保留为兼容 flag（仍须配 `--root`） |
| `--root DIR --allow-shell [--sandbox]` | 单条前台命令 | 与 `--allow-read` / `--share-project` / `--allow-edit` 互斥；命令在 root 下执行，默认**无沙箱**；`--sandbox` 启用 Windows Job Object（512 MiB / 32 进程 / 关闭清理）加 Low 完整性写隔离（root 外写入被内核拒绝，`TEMP`/`TMP` 指到 `<root>\.rcc-sandbox-tmp`，msys/Cygwin 程序不能运行）或 Linux Landlock 写隔离（写限制在 root，`TMPDIR` 指到 `<root>/.rcc-sandbox-tmp`），macOS 拒绝；每次调用六位确认码，默认 10 s、最长 60 s 超时；`0.3.59` 起可带可选 `stdin` 文本（≤16384 字节、无 NUL）经管道一次性写入命令，预览新增 `stdin <shown>` 行，`--sandbox` 下不支持（返回 `Shell stdin is not supported under the sandbox`，见 [100](docs/100-shell-stdin.md)）；stdout+stderr 合并读取上限 4 MiB，超过即终止进程树并失败（每流仍保留 32 KiB）；`--root` 下的 `RCC.md` 仍自动注入；详见 [69 · Shell 沙箱](docs/69-shell-sandbox.md)、[70 · 低完整性写隔离](docs/70-low-integrity-sandbox.md) 与 [71 · Linux 沙箱临时目录](docs/71-linux-sandbox-tmpdir.md) |
| `--trust-hooks DIR` | 项目事件钩子 | 加载 `DIR/.rcc/hooks.json`（`PreToolUse` / `PostToolUse` / `Stop` / `UserPromptSubmit`）；仅显式传入才生效；与文件/Shell 授权独立；命令以当前用户权限在 `DIR` 执行，**无沙箱**；`UserPromptSubmit` 在模型请求前运行，block/失败/超时/非法输出 fail-closed 且不发起模型请求；无效/缺失配置拒绝启动；`/clear`、成功切换模型或恢复会话撤销信任 |
| `--trust-skills DIR` | 项目技能来源 | 显式信任 `DIR/.rcc/skills`（与 `--root` 独立）；系统提示索引只列 `source:name` + 描述（项目源仅此 flag 暴露），`Skill` 工具按名展开正文（≤32 KiB，按次读取，不预注入）；`--allow-edit` / `--allow-shell` 下模型技能关闭；`/clear`、成功切模型、`/resume` 撤销项目来源 |
| `--allow-subagent` | 只读子代理 | 在 `--root` + `--share-project` 或 `--allow-read` 之上暴露同步只读 `Subagent`（默认关闭）；与 `--allow-edit` / `--allow-shell` 互斥；不新增文件/Shell 权限；内层 4 轮、摘要 ≤8 KiB；子请求 token/缺失计数计入父 `/usage`；`Subagent` 的 `ask` 规则命中时先打印有界转义 prompt 预览再要求六位确认（默认 `--allow-subagent` 的 `Allow` 不询问），`Read`/`Glob`/`Grep`/`Skill` 仍不支持 `ask` |
| `--mcp-config FILE` | MCP stdio 服务器 | 显式加载仅含 `stdio` 服务器的配置，启动时发现并校验工具，注册为 `mcp__server__tool`；每次调用六位确认；结果 ≤16 KiB；超时/取消向远端发取消通知；增强终端握手/列表/调用响应 ESC（0.3.49）；支持与文件/Shell 参数组合，不持久化 |
| `--rules FILE` | 目标级权限规则 | 显式加载严格 JSON（≤16 KiB、1..64 条），按 `tool` + `match` glob + `decision`（allow/ask/deny）调整**已启用**工具的调用决策；CLI 授权是硬下限、Deny 优先；仅 `Edit`/`Write`/`Shell`/`Mcp` 的 `allow` 可跳过六位确认（仍显示预览）；`ask` 现支持 `Edit`/`Write`/`Shell`/`Mcp`/`Subagent`/`Read`（`Subagent` 命中时先预览 prompt 再六位确认；`Read` 命中时读取前打印 `READ <path>` 再六位确认，`0.3.60` 起，见 [101](docs/101-read-ask-rules.md)；`Glob`/`Grep`/`Skill` 仍拒绝）；`Mcp` 规则可带可选 `arguments`（参数名 → glob，1..8 个，值必须是字符串；工具名与全部列出参数同时命中才算规则命中，`0.3.58` 起，见 [99](docs/99-mcp-argument-rules.md)）；`Glob`/`Grep` 按**实际候选文件路径**过滤（Deny 隐藏，有 Allow 规则时充当白名单）；`chat` 中随 `/clear`、成功切模型、`/resume` 清空；详见 [29](docs/29-permission-rules.md) 与 [30](docs/30-permission-path-filter.md) |
| `--trust-rules DIR` | 项目规则来源 | 显式信任 `DIR/.rcc/rules.json`（严格校验、拒绝链接/重解析点、≤16 KiB、1..64 条）；与 `--rules FILE` 合并后仍按 Deny > Ask > Allow 取最严格结果，CLI 授权是硬下限；`chat` 中随 `/clear`、成功切模型、`/resume` 撤销；未传本参数时 `--root` 运行另有 deny-only 自动发现（allow/ask 需显式信任）；详见 [31 · 项目权限规则文件](docs/31-project-rules.md) |
| `~/.rcc/rules.json` | 用户规则来源 | 自动加载（Windows `%LOCALAPPDATA%\.rcc\rules.json`，Unix `$HOME/.rcc/rules.json`）；不存在视为无规则；`.rcc`/文件须为非链接真实目录/普通文件，严格校验 ≤16 KiB、1..64 条；与 CLI/项目规则合并后仍取最严格结果且受 CLI 硬下限约束；无效文件启动失败；详见 [33 · 用户级权限规则文件](docs/33-user-rules.md) |
| `--rules-audit FILE` | 权限审计日志 | 显式追加 JSONL：每次调用一条 `phase=precheck`（`time_ms` / `tool` / 目标前 256 字符 / `base` / `decision` / `repeated_denial` / `rule_source` / `rule_match` / `rule_matches`）加一条 `phase=result`（`status` / `approval`，`approval` 为 `auto` / `confirm` / `remembered` / `none`，`status=denied` 时另带封闭 `reason`：`base_deny` / `rule_deny` / `repeated_denial` / `audit_failed` / `read_unavailable` / `execution_deny`）；追加时持有 `<FILE>.lock` 跨进程独占锁，`RCC_AUDIT_ROTATE_BYTES` 可按大小轮转，`RCC_AUDIT_ROTATE_GENERATIONS=1..=16`（缺省 1）保留 `<FILE>.1..<FILE>.N` 多代备份；拒绝链接/非普通文件、启动时验证可写；预检写失败使调用失败闭合（`permission audit failed`），结果写失败仅告警；`chat` 中随授权清空、不随子代理继承；详见 [35](docs/35-rules-audit.md)、[56](docs/56-permission-result-audit.md)、[58](docs/58-rule-source-audit.md)、[61](docs/61-audit-rotation.md)、[62](docs/62-approval-audit.md)、[95](docs/95-result-denial-reason.md) 与 [96](docs/96-allow-always-approval.md) |

- **数据边界**：问题与授权的相对文件名会发送给所配置的服务；工具调用成功后还会发送相应内容。只选择愿意分享的文件，避免 `.env`、密钥和私人数据；`.gitignore` 无法排除所有敏感信息。
- **共享项目扫描**：与本地 `glob`/`grep` 同一套并行扫描实现（`WalkBuilder::build_parallel()`，线程封顶 8）——分层 `.gitignore`、跳过点文件/链接/常见构建目录/部分密钥文件/>64 KiB 文件，UTF-8 或带 BOM UTF-16 LE/BE；上限 10,000 文件 / 16 MiB 解码文本 / 50,000 遍历项 / 64 层目录。规则栈与预算语义详见 [46](docs/46-search-parallel.md)。
- **写操作审批**：默认每次修改独立审批；仅显式 `--rules FILE` 中 `Edit`/`Write` 的 `allow` 命中时可跳过六位确认（仍显示 diff 预览、提交锁与检查点）。审批时直接回车拒绝；支持原始键盘事件的终端可按 ESC / Ctrl+C 取消该轮；管道审批读取整行，EOF 拒绝。六位数字确认码必须精确输入后接 LF/CRLF，多余空格或制表符会被拒绝；在确认码后加 `!`（如 `123456!`）表示本次 `Always`：仅记住当前问题内完全相同的调用（工具与完整参数一致，调用 ID 不参与），后续相同 `Ask` 不再询问但预览仍显示；首次 `Always` 审计记 `confirm`，后续记 `remembered`；当次 `Once` 不记忆；新问题、新进程、新 `Registry` 与只读子代理不继承；`Deny`、CLI 授权下限、连续拒绝与审计写失败始终优先；不会写入规则文件；`rcc edit apply` 等 CLI 入口仍只审批当次。
- **Shell 审批与执行**：`--allow-shell` 启用时只暴露 `Shell` 工具，每次命令先显示 `SHELL <root>`、命令文本与 timeout 再要求当次六位码（加 `!` 可在当前问题内记住同一命令）；`--rules` 的 `Shell` `allow` 命中时只显示预览、跳过确认，`deny` 命中时不执行。拒绝不启动进程。`--sandbox` 时审批预览与结果首行会标记 `sandbox: job-object+low-integrity`（Windows）或 `sandbox: landlock`（Linux）；执行期间 Ctrl+C / ESC 会结束整个进程树；stdout+stderr 合并读取超过 4 MiB 也会终止进程树并返回 `Shell output exceeded 4 MiB; process tree terminated`（不返回已保留片段）；非零退出码以 `exit_code: N` 返回给模型。`--allow-shell` 下 `/skill` 展开被禁用，状态行显示 `shell:confirm`。
- **权限规则文件**：`--rules FILE` 对 `Read`/`Edit`/`Write` 匹配调用 `file_path` 原文，`Shell` 匹配原始命令文本（不解析 shell 语法，`echo *` 会匹配 `echo ok && ...`），`Subagent` 匹配 `prompt`，`Mcp` 匹配完整工具名、`0.3.58` 起可带可选 `arguments`（参数名 → glob，值必须是字符串；全部列出参数命中才算规则命中，见 [99](docs/99-mcp-argument-rules.md)）；`Glob`/`Grep` 的规则在搜索时逐**实际候选文件路径**过滤：Deny 命中即隐藏，存在任意 Allow 规则时只保留 Allow 命中的路径（白名单）；`Read` 的 Allow 不会自动扩大到 Glob/Grep（需要按工具分别配置），但 `Read` 的 Deny 会自动隐藏 `Glob`/`Grep` 命中的候选路径（`0.3.25` 起，仅传播 Deny，见 [66](docs/66-read-deny-filter-search.md)）。`0.3.47` 起 `Subagent` 规则支持 `ask`：命中时启动前打印有界转义 prompt 预览（最多 512 字符并附原字节数）并要求六位确认，拒绝返回 `Declined` 且不启动子代理；默认 `--allow-subagent` 仍是不询问的 `Allow`。`0.3.60` 起 `Read` 规则也支持 `ask`：命中时在读取前打印转义后的 `READ <path>` 并要求六位确认（`!` 可记入本问题内的精确调用记忆，之后仍打印 `READ` 行但不再询问），拒绝返回 `Declined` 且不读，审计 `approval` 记 `confirm`/`remembered`；见 [101](docs/101-read-ask-rules.md)。规则文件是显式可信输入；完整格式、优先级与安全边界见 [29](docs/29-permission-rules.md) 与 [30](docs/30-permission-path-filter.md)。
- **项目规则信任**：`--trust-rules DIR` 只读取 `DIR/.rcc/rules.json`，要求 `.rcc` 与 `rules.json` 都是非链接的真实目录/普通文件；缺失、非法或超限在启动时拒绝（CLI 退出码 2 / `chat` 启动失败）。与 `--rules FILE` 合并后按 **Deny > Ask > Allow** 取最严格结果，CLI 未授权的工具无法被项目规则打开；但项目 `allow` 在已授权能力内可跳过确认，因此必须显式信任该目录。`chat` 中随 `/clear`、成功切模型、`/resume` 撤销；`--resume` 不能与它同用；`0.3.43` 起 `--root` 运行另有 deny-only 自动发现（缺失视为无规则，仅接受 deny，allow/ask 须显式信任，`RCC_NO_PROJECT_RULES=1` 跳过，见 [84](docs/84-project-rules-auto-discovery.md)）；详见 [31](docs/31-project-rules.md)。
- **用户级规则**：`~/.rcc/rules.json`（Windows `%LOCALAPPDATA%\.rcc\rules.json`）存在时自动加载，`.rcc`/文件须为真实非链接目录/普通文件，缺失视为无规则，非法/超限启动失败；与 `--rules`、`--trust-rules` 合并后仍按 **Deny > Ask > Allow** 并受 CLI 硬下限约束。用户级 `allow` 同样可在已授权能力内跳过确认，请保持 `.rcc` 仅当前用户可写；设置 `RCC_NO_USER_RULES=1` 可跳过用户规则（不访问/校验该文件），`0`/缺省保持原行为，其它值启动失败；详见 [33](docs/33-user-rules.md) 与 [55 · 用户规则禁用开关](docs/55-user-rules-disable.md)。
- **权限审计**：`--rules-audit FILE` 对每次工具调用追加两行 JSONL：`phase=precheck` 记录 `time_ms`、`tool`、目标前 256 字符（`Mcp` 仅工具名）、`base`、`decision`、`repeated_denial`、`rule_source`（命中规则的来源 `cli` / `project` / `user`；未命中规则为 `base`；连续拒绝计数触发为 `repeated_denial`）、`rule_match`（命中的 pattern 或 `null`）与 `rule_matches`（按 user → cli → project 加载顺序列出本次调用匹配的全部目标规则，每项含 `source` / `decision` / `match`；无命中为 `[]`；不受 base 下限与 `repeated_denial` 影响；`Glob`/`Grep` 调用级为空数组）；工具执行后再追加 `phase=result`，记录按 Outcome 映射的 `status`（`ok` / `denied` / `declined` / `failed` / `cancelled` 等）与 `approval`（`auto` 跳过确认 / `confirm` 走六位确认 / `remembered` 当前问题内命中已记住审批 / `none` 未进入审批）；`status=denied` 时另带封闭 `reason`（`base_deny` / `rule_deny` / `repeated_denial` / `audit_failed` / `read_unavailable` / `execution_deny`），其他状态不带，`denied` 仍不写 `message`。追加时持有 `<FILE>.lock` 跨进程独占锁；设置 `RCC_AUDIT_ROTATE_BYTES`（`1024..=1073741824`）时在写入前按大小轮转到 `<FILE>.1`（单备份；`0.3.45` 起可用 `RCC_AUDIT_ROTATE_GENERATIONS=1..=16` 保留 `FILE.1..FILE.N` 多代，轮转前预校验全部槽位，非法值联网前退出 2）。文件已存在时拒绝链接/重解析点与非普通文件，启动时尝试追加打开；预检写失败返回 `Tool denied: permission audit failed (...)` 且不执行工具，结果写失败只在 stderr 告警。不记录审批码与工具输出/结果正文；子代理内部不重复记录；详见 [35](docs/35-rules-audit.md)、[56](docs/56-permission-result-audit.md)、[58](docs/58-rule-source-audit.md)、[61](docs/61-audit-rotation.md) 与 [62](docs/62-approval-audit.md)、[96](docs/96-allow-always-approval.md)。
- `--trace-tools` 在 stderr 显示工具名及结果状态，不打印参数和内容。项目授权不持久化；`/clear`、成功切换模型、恢复会话清除文件权限。

### 模型切换

通过环境注入所选协议的密钥，模型 ID 以账号实际可用值为准。`RCC_PROVIDER` 默认 `openai`，也可设为 `anthropic` 或 `协议:模型ID`；两种协议的密钥、地址独立，不会自动切换或重试。自定义地址允许 HTTPS 或回环 IP 的 HTTP；客户端不跟随重定向、不读取系统代理。

| 协议 | 密钥 / 默认模型 | 地址 |
|---|---|---|
| `openai` | `OPENAI_API_KEY` / `OPENAI_MODEL` | `OPENAI_BASE_URL` 默认 `https://api.openai.com/v1`，追加 `/chat/completions` |
| `anthropic` | `ANTHROPIC_API_KEY` / `ANTHROPIC_MODEL` | `ANTHROPIC_BASE_URL` 默认 `https://api.anthropic.com/v1`，追加 `/messages`；未带 `/v1` 时追加 `/v1/messages` |

OpenAI 要求单选 SSE、`finish_reason` 与 `[DONE]`；Anthropic 使用 `anthropic-version: 2023-06-01`，要求普通文本或客户端工具块、`stop_reason` 和 `message_stop`。`max_tokens` 取窗口的 1/8 向上取整，最多 4096。未支持图片、扩展思考和服务端工具。

```powershell
# 已通过环境配置 ANTHROPIC_API_KEY 后
$env:RCC_PROVIDER='anthropic'
$env:ANTHROPIC_MODEL=Read-Host '输入可用的 Anthropic 模型 ID'
.\target\release\rcc.exe models
.\target\release\rcc.exe doctor
.\target\release\rcc.exe chat
```

`rcc doctor` 只检查目录存在与配置格式，不联网、不打印密钥或服务地址、不验证账号可用性；退出码 2 表示配置或目录问题（交互中也可 `/doctor`）。`models` 只列本地环境定义的默认模型配置，不联网验证；`/model anthropic` 选默认配置，`/model openai:模型ID` 覆盖本次模型。参见[协议设计与验收](docs/15-providers.md)。

### MCP：stdio 与内存演示

无需 API Key 的内存演示通过 `rmcp` 客户端连接进程内模拟服务；`--config FILE` 还支持 `transport: "stdio"` 启动真实子进程（`command`、可选 `args` 与 `cwd`）。每条 CLI 命令独立连接、发现、列举并关闭；以下示例不会产生模型费用：

```powershell
.\target\release\rcc.exe mcp status
.\target\release\rcc.exe mcp list
.\target\release\rcc.exe mcp schema openai
.\target\release\rcc.exe mcp schema anthropic
.\target\release\rcc.exe mcp call demo.echo '你好 Rust'
.\target\release\rcc.exe mcp call demo.count '你好 Rust'
```

`demo.echo` 原样返回文本，`demo.count` 统计 Unicode 标量值（示例为 7，含空格）。参数限 1–1024 个非控制字符。每次调用先显示本地参数和六位确认码，核对后输入当次数字回车；直接回车或 EOF 拒绝。参数会显示在终端，命令行也可能保留在 Shell 历史中，请使用合成数据。

```json
{"servers":[{"name":"demo","mode":"discover","transport":"stdio","command":"python","args":["server.py"]}],"timeout_ms":2000}
```

```powershell
.\target\release\rcc.exe mcp --config .\stdio.json list
.\target\release\rcc.exe mcp --config .\stdio.json call demo.echo '你好 stdio'
```

内置默认配置与 [示例配置](examples/mcp-memory.json) 一致。`rcc mcp --config FILE` 显式加载配置，不会自动扫描仓库。`mode` 可选 `discover`（2026-07-28）和 `initialize`（2025-11-25），服务器名在配置内唯一；`schema` 命令仅导出两种模型格式，用于检查转换结果。

**Agent 动态工具**：`-p PROMPT --mcp-config FILE` 或 `chat --mcp-config FILE` 显式加载仅含 `stdio` 服务器的配置；启动时连接、发现并校验 `tools/list`（≤64 个、名字唯一/合法、`inputSchema.type == "object"`、单个 schema ≤16 KiB），把工具注册为 `mcp__server__tool` 发给模型。每次调用必须单独提交并经六位确认码，结果（含 `isError`）截断到 **16 KiB**；`timeout_ms` 超时或取消时丢弃 `call_tool` future 并向服务器发送 `notifications/cancelled`，随后关闭客户端并清理子进程树。未传 `--mcp-config` 时不出现任何 `mcp__` 工具；`memory` 服务器不能用于 Agent 配置；`Subagent` 子代理内不开放 MCP。详见 [28 · MCP stdio 与动态工具](docs/28-mcp-stdio.md)。

---

## 核心功能

### 8 个工具

| 工具 | 说明 | 参数 |
|---|---|---|
| `Read` | 读取已授权快照中的相对路径 | `file_path`（必需） |
| `Glob` | 按 glob 找相对路径（`/` 分隔，`*` 不跨目录，`**` 可跨目录） | `pattern`（必需） |
| `Grep` | 按 Rust 正则逐行匹配（行号从 1 开始，单行最多 200 字符） | `pattern`（必需） |
| `Edit` | 精确替换已 Read 的授权文件 | `file_path`、`old_string`、`new_string`、`replace_all`（可选） |
| `Write` | 新建授权文件（不覆盖） | `file_path`、`content` |
| `Shell` | 在授权 root 前台执行一条命令（需 `--allow-shell`） | `command`（必需，≤4096 字节、非空白、无 NUL）、`timeout_ms`（可选，100..60000，默认 10000）、`stdin`（可选，≤16384 字节、无 NUL；`--sandbox` 下不支持） |
| `Subagent` | 在独立上下文中运行同步只读子代理（需 `--allow-subagent` + `--share-project` 或 `--allow-read`） | `prompt`（必需，≤4096 字节、非空白、无 NUL）、`description`（可选，trim 后非空、≤120 Unicode 字符、无控制字符；仅在 Ask 审批预览显示） |
| `Skill` | 按名加载一个已索引技能正文（系统提示含名字 + 描述；普通聊天/只读/文件快照/MCP/子代理父模式提供，编辑/Shell 模式关闭；子代理内部不提供） | `name`（必需，≤128 字节、非空、无控制字符；可用 `source:name` 消歧） |

- `Glob` 最多显示前 200 个路径、`Grep` 最多前 100 行，输出约 32 KB 封顶，截断时标 `[truncated: shown/total]`；模式 1–512 字节；无匹配显示 `No matches`。
- 只读工具与 `Skill` 每组最多 4 个并行、按原输入顺序回填；含 `Edit`/`Write`/`Shell`/`Subagent` 的批次要求只有一个调用，否则整批拒绝（Shell/Subagent 与其它工具混批分别返回 `Submit Shell alone` / `Submit Subagent alone`）。
- 工具描述是能力导向的（`0.3.2` 起；`0.3.4` 增补 `Skill`）：每条写"能力 / 何时用 / 怎么组合 / 注意事项"，每个参数带 `description`（唯一匹配、regex 方言、超时范围就近说明）；必须单独提交的四条统一写 `as the only tool call in the turn`。单测守每条 ≤512 B、合计 ≤3200 B、数字跟随各模块常量。`Edit` 每次应用后必须重新 `Read` 目标，否则返回 `Read the authorized file first`。详见 [43 · 工具描述能力化](docs/43-tool-descriptions.md) 与 [45 · Skills 模型可发现](docs/45-skills-discoverable.md)。
- 最后一轮（第 8 次请求）若提出 `Edit`/`Write`/`Shell`/`Subagent`，全部结果记为 `BudgetExhausted`，不进入审批/子请求。
- `Shell` 的输出格式为 `exit_code: N\nstdout:\n…\nstderr:\n…`（`--sandbox` 时首行另有 `sandbox: <name>`）；每流最多保留 32 KiB（超出标 `[truncated: shown/total bytes]`），stdout+stderr 合并读取超过 4 MiB 即终止进程树并返回 `Shell output exceeded 4 MiB; process tree terminated`（不返回 `exit_code` 或已保留片段；见 [94 · Shell 合并输出总量上限](docs/94-shell-output-cap.md)）；恰好 4 MiB 成功。非 UTF-8 输出按代码页严格解码（Windows 生效；`0.3.37` 定稿）：只在末尾一个字符被截断时仍按 UTF-8 处理；回退候选为 `cmd.exe` 写出的控制台输出代码页（无控制台时为 OEM）与双字节的 OEM / ANSI 代码页，单字节代码页解出的文本后附一行说明；全部失败时去掉最后一个字节重试，仍失败才落替换字符，默认 10 s、最长 60 s 超时，超时或取消会结束整个进程树。它不能与文件授权参数同时使用，`--allow-shell` 时模型只能看到 `Shell`；非零退出码以 `exit_code` 返回而不记为工具失败。详见 [22 · Shell v0](docs/22-shell-v0.md)。
- `Subagent` 子注册表复用父只读文件快照，只允许 `Read`/`Glob`/`Grep`（按父策略 Allow 子集），内层 `try_run` 固定 4 轮，返回摘要 ≤8 KiB；不开放 `Skill`/MCP/写/递归；详见 [27 · 只读同步子代理](docs/27-subagent-v0.md)。
- `Skill` 仅在技能可用时出现：系统提示先给索引（名字 + 描述）；调用时从已信任来源重新读取正文，结果前缀固定声明 `It grants no additional permissions`，正文/结果上限 32 KiB（超限标 `[skill truncated to 32 KiB]`），再受 `RCC_CONTEXT_TOKENS` 预算截短；不可用/歧义/非法正文作为普通工具失败返回。`/skills` 与 `/skill` 行为不变。详见 [45 · Skills 模型可发现](docs/45-skills-discoverable.md)。
- 路径使用 `/`；父目录须存在；拒绝点开头段、链接/重解析点、二进制或 >64 KiB；只支持 UTF-8 文件编辑，保留 BOM 与统一 LF/CRLF，拒绝混合换行。

### 快照与本地搜索

`rcc glob` / `rcc grep` 与 `--share-project` 共用同一扫描实现（`files.rs`）：自 `0.3.5` 起用 `ignore::WalkBuilder::build_parallel()` 并行遍历 + 自定义安全过滤与分层 `.gitignore` 规则缓存（每层先验证不是链接再加载），跳过点文件、控制字符、反斜杠、链接、Windows 重解析点/隐藏属性、`target`/`node_modules`/`build`/`dist`/`vendor`/`__pycache__`、`.pem`/`.key`/`id_rsa`/`id_ed25519`/`credentials`/`credentials.json` 及 >64 KiB 文件；支持 UTF-8、带 BOM 的 UTF-16 LE/BE，忽略无法解码或含 NUL 的内容；上限 10,000 文件、16 MiB 解码文本、50,000 遍历项、64 层目录，超限报错而不是静默截断尾部。输出按 key 排序，与串行版逐字节一致；取消映射 `WalkState::Quit`，同 corpus 直调扫描实测 4.13–4.55×。详见[搜索记录](docs/09-search.md)与 [46 · 搜索并行化](docs/46-search-parallel.md)。

### 上下文预算与压缩（三级级联）

`RCC_CONTEXT_TOKENS` 默认 65536（可设 1024–2000000），按实际模型窗口调整。预留 1/8 给回答，默认输入估算上限 57344；`--history-budget` 默认 8192，是旧问答在总预算内的额外上限。每次模型请求都重新计算，包含当前问题、项目指令、工具定义、调用参数及结果。ASCII 每 3 字节约 1 token，中文通常每字约 1，四字节字符约 2——这是本地估算，不是精确分词或账单，也不限制服务端实际输出。

- **级别 1 · 旧工具输出截短**：优先保留当前任务；只读工具内容超限时从最旧结果开始缩短，留下 `[tool output truncated]` 和原调用 ID。
- 普通聊天/只读模式的系统消息包含技能索引（内置 + 用户技能，项目技能仅 `--trust-skills DIR` 时出现；最多 4 KiB，单条描述展示最多 512 字节，超限标 `[skill index truncated: shown/total entries]`）；正文不预注入，由 `Skill` 工具按调用加载。技能索引与 `Skill` schema 计入固定上下文估算。
- 编辑模式需要完整文件：请求带 `Edit` 工具时不做 tool 输出去截短，超限直接返回 `ContextFull`，请缩小输入或换更大窗口的模型；编辑/Shell 模式下不注入技能索引，也不提供 `Skill` 工具。
- **级别 2 · 本地模板摘录**：历史较长时自动尝试保留最近两对完整问答和最多 16 对更早问答的结构化本地摘录（`Details` / `Completed` / `Active` / `Blocked` / `Next Move` / `Relevant Files`，总预算最多 1024 token；本地无信号字段如实标 `not inferred` / `not tracked locally`）；第一条 `Q` 完整逐字时省略重复的 `Objective`，长粘贴导致 `Q` 被截断时保留短 `Objective`；每段截取上限按剩余预算在 32/16/8/4 token 间自适应。`/compact` 可提前启用，空间太小或没有收益时回退到最近完整问答；摘录会遗漏细节，`/history` 与原 JSONL 不变。`/compact off` 恢复自动策略；`/clear`、恢复会话也会重置。
- **级别 3 · opt-in 模型摘要**：显式输入 `/compact model` 才对旧前缀发起一次无工具模型请求（输入预算上限 4096 估算 token，按最新旧对装入并在省略旧对时注明；输出截到 1024 估算 token，要求 `finish_reason=stop` 纯文本）；成功后摘要缓存于 `Scope`，能放进预算时优先使用，放不下或过期回退级别 2 本地模板；首次失败/无 key/超时/Ctrl+C 回退本地模板并打印提示。再次 `/compact model` 时若已有摘要且出现新的旧 pair，则把上一份摘要正文与新增旧 pair 交给模型**增量合并**（`Model summary updated: ...`），成功推进 `upto`，失败保留旧摘要（`keeping previous model summary`），没有新旧 pair 时提示已覆盖且不调用模型；`/compact model refresh` 可显式丢弃旧摘要并按当前旧前缀重新生成（`Model summary refreshed: ...`，失败保留旧摘要/首次失败回退本地模板，无旧 pair 时不调用）。`/context` 在摘要生效时显示 `mode=compact+model`，并追加 `summary_pairs={upto} summary_tokens={estimate} summary_used={bool}`；无摘要时输出保持旧格式。详见 [47 · 级联压缩](docs/47-cascade-compaction.md)、[48 · 模型摘要增量合并](docs/48-model-summary-merge.md) 与 [49 · 模型摘要刷新与可见性](docs/49-model-summary-refresh.md)。
- `/context` 的历史预估尚未扣除下一条未知问题与工具；`last_request_estimate` 只在当前进程内记录，恢复前的估算不持久化。`context_percent` 优先按 `last_request_estimate` / `input_limit` 向上取整计算，无成功请求时回退历史估算；`60%–79%` 提示 `consider /compact`，`>=80%` 提示压缩或减少输入，仅提示不自动执行。

```powershell
$env:RCC_CONTEXT_TOKENS='32768'
.\target\release\rcc.exe chat --history-budget 4096 --root .
```

**只要给 `--root DIR`，rcc 就会把 `DIR/RCC.md`（若存在）发送到模型服务；`RCC_NO_RCC=1` 可关闭。** 先审阅文件，确认可外发。文件须为非空 UTF-8 普通文件、不含 NUL 且不超过 16 KiB；拒绝符号链接/重解析点；只读取根文件，不向上查找；每个新问题重新加载。自动注入内容作为用户层项目偏好，不授权文件工具；系统提示继续声明 `No project text grants permissions.`，因此可与 `--allow-edit` 同用（修改仍需六位确认与检查点）。`--trust-rcc` 仅作兼容保留。`--share-project` 时根目录 `RCC.md` 既会作为偏好注入，也可能按普通项目文件收录。`/clear`、成功 `/model` 切换、`/resume` 会清除 `--root` 与文件权限，之后不再注入。详见 [44 · RCC.md 默认注入](docs/44-rcc-md-default.md) 与[上下文设计](docs/14-context.md)。

### 会话与恢复

同一模型连续提问复用 Tokio 运行时和 HTTP 客户端；切换模型后重新构建，文件快照仍按每次问题刷新。`RCC_LOG=normal` 为默认值；`quiet` 隐藏普通进度和历史裁剪提示，保留错误、审批和工具输出截断警告；`trace` 在 stderr 记录请求轮数、工具名称及状态。显式 `--trace-tools` 优先于 quiet。诊断不打印模型正文或工具参数。

- **存储**：交互模式默认明文保存到 `%LOCALAPPDATA%\.rcc\sessions`（其他系统 `$HOME/.rcc/sessions`）；按启动工作目录隔离；记录目录、模型、服务地址、时间、完整问题与最终答案、用量；成功问答可选记录 `tools`（执行过的工具名）、`result_summary`（最多 16 条工具状态）与 `compressed`（末次请求是否使用本地摘录），空字段不写入，旧日志可直接读取。工具参数/结果正文和授权不存入日志；恢复后问答会再次发给模型；恢复不重新执行任何工具。存储不可用时打印一次 `session save failed` 警告并降级为内存会话继续交互（后续不再自动落盘）；存储恢复后可用 `/save` 人发起一次重试——首次创建失败则新建日志写入全部内存问答，续写失败则对原日志追加未落盘问答，成功即恢复常规落盘，失败保持降级且不改变退出码；外改/锁冲突等完整性错误仍退出码 2；任何会话都可把当前问答用 `/export PATH` 导出为 Markdown 新文件；`/save PATH` 可把当前问答另存为任意路径的 JSONL 快照（明文、拒绝覆盖、不自动建父目录、空会话与 `--no-save` 拒绝），恢复后追加写回快照而原日志不变；`/sessions prune KEEP [--dry-run] [--older-than DAYS]` 可手动清理当前目录旧会话（最近优先保留 KEEP、当前会话保护、忙碌跳过、不删 `.lock`/检查点/其它目录；`--older-than` 只筛最后一条记录早于 cutoff 的候选）；详见 [25 · 会话元数据与清理策略](docs/25-session-metadata.md)、[34 · 会话保存失败降级](docs/34-session-save-fallback.md)、[39 · 会话保存重试](docs/39-session-save-retry.md)、[51 · 会话导出](docs/51-session-export.md) 与 [52 · 会话清理](docs/52-session-prune.md)、[87 · 会话按龄清理](docs/87-session-prune-older-than.md)。
- **恢复**：`--resume [ID|PATH]` 选择当前目录最近有效会话、指定 ID 或 `/save PATH` 写出的快照（任意路径的普通非链接文件，`meta.id` 为合法 16 位 id、`version=1`、`meta.cwd` 匹配当前目录，侧车锁为 `<PATH>.lock`）；恢复只允许沿用原模型和服务地址，不能附带文件授权；不带 `--no-save` 时可用 `/resume [ID|PATH]` 切换。恢复逐行读取，遇到未以换行结尾的尾行时，只查看或取消不会改写原日志；首次追加用同目录临时文件保留有效前缀并写入新记录；检测到日志长度或修改时间变化则停止写入并退出。
- **上限**：单日志 16 MiB；`--no-save` 内存模式对问答文本与结构大小之和也设 16 MiB；每会话最多 100,000 对完整问答，达到上限后请 `/clear`；旧版本超出条数的日志不会被列出，显式恢复会拒绝并保留原文件。
- **用量**：OpenAI 交互模式默认请求 `stream_options.include_usage`；兼容服务不支持时设 `RCC_INCLUDE_USAGE=0`。没有回传用量的成功请求单独计数。详见[会话记录与验收](docs/11-session.md)。

**隐私**：问答可能包含代码和私密信息；日志与检查点不自动过期、不自动清理，关闭会话后可手动删除对应会话目录中的 `.jsonl` / `.lock` 及检查点文件（保留与清理约定见 [25](docs/25-session-metadata.md)）。

### 编辑、审批与检查点

本地命令默认只向 stderr 输出统一差异；加 `--apply` 后再检查差异、输入当次显示的六位数字回车才会写盘；直接回车或输入 `no` 拒绝。示例假设 `notes.txt` 已有一处 `旧标题`：

```powershell
.\target\release\rcc.exe edit notes.txt --root . '旧标题' '新标题'
.\target\release\rcc.exe edit notes.txt --root . '旧标题' '新标题' --apply
.\target\release\rcc.exe write draft.txt --root . '第一版'
```

- `Edit` 精确匹配且要求唯一，`--all` 允许从左到右替换全部非重叠命中；`Write` 只新建、不覆盖；路径使用 `/`，父目录须存在；不接受点开头路径段、链接、二进制或 >64 KiB 文件。
- 命令行参数可能留在终端历史中，避免输入秘密。`Edit` 保留已有 BOM 与统一 LF/CRLF，拒绝混合换行；替换后的总长度在替换前按出现次数复核，超过 64 KiB 拒绝。
- 成功写入后保留 stderr 的 `Checkpoint: rcc-...` 编号。可在另一进程预览或批准恢复，必须使用原目录、原相对路径，且当前字节仍等于当时的写入结果；**恢复新建文件会删除该文件**，恢复操作本身不会再建检查点。

```powershell
$id = Read-Host '输入 Checkpoint 编号'
.\target\release\rcc.exe restore notes.txt --root . $id
.\target\release\rcc.exe restore notes.txt --root . $id --apply
```

- **模型模式**：`--allow-edit FILE` 只授权一个确切文件；已有文件必须先由模型 `Read` 再提出 `Edit`；目标不存在时只开放 `Write`；默认每次修改独立审批，仅显式 `--rules` 的 `allow` 命中时可跳过确认（仍保留预览/锁/检查点）；最终以本地 `Applied` 及文件状态为准。
- **检查点**：明文保存修改前后内容，位于 `%LOCALAPPDATA%\.rcc\checkpoints`（其他系统 `$HOME/.rcc/checkpoints`），不自动过期。新记录核对操作类型和前后内容；旧记录必须显式包含 `before`。清理此目录后相应恢复功能失效。保存时先写 `.rcc-stage-*` 临时文件并 `sync_all`，再原子发布为 `rcc-<16位>`；提交锁内会清理上次强杀遗留的 `.rcc-stage-*`，合法检查点不会被清理。
- **提交锁**：使用同一用户状态目录的新版 RCC 进程在提交阶段共享 `.rcc/commit.lock`（`try_lock`），锁忙时拒绝本次提交，需重新预览；锁只覆盖提交阶段，不覆盖审批等待。锁文件可保留，不要在程序运行时删除；持锁进程被强杀后操作系统会自动释放锁。
- **并发窗口**：外部编辑器不参与这把锁，最终内容检查与文件替换之间仍有竞争窗口；不保证完整保留 ACL、扩展属性或硬链接关系。仅在可信且稳定的目录使用。详见[第二批审查](docs/review/09-file-commit.md)与[审批与恢复](docs/review/22-approval.md)。

### 技能

`skills`（复数）离线列出或预览，`skill`（单数）把选中技能正文、显式指定的参考资料和任务发给当前模型。先预览再调用。两个内置示例已编译进程序，单独使用 EXE 也能运行。普通 Agent 会话里，模型还会看到当前可用技能的名字 + 描述索引，并可通过 `Skill` 工具按名取正文：

```powershell
.\target\release\rcc.exe skills
.\target\release\rcc.exe skills builtin:rust-review
.\target\release\rcc.exe skill learning-driven-development '为会话导出功能设计验收计划'
.\target\release\rcc.exe skill rust-review --ref checklist.md '审阅以下代码：fn main() {}'
.\target\release\rcc.exe -p '按 review 技能检查 a.rs' --root . --allow-read a.rs
```

单次 `skill` 不提供项目工具（也不暴露 `Skill` 工具）；需要审阅本地源码时，在 `chat` 中单独授权：

```powershell
.\target\release\rcc.exe chat --root src --allow-read skills.rs --no-save
```

```text
/skills
/skills rust-review
/skill rust-review --ref checklist.md 请读取 skills.rs，检查错误处理和资源限制
```

**编写自己的技能**：用户目录 `%LOCALAPPDATA%\.rcc\skills`（其他系统 `$HOME/.rcc/skills`）；项目目录 `<DIR>/.rcc/skills`，只有 `--trust-skills DIR` 才参与模型索引与发现（`-p` 与 `chat` 均可用）。每项放在 `<name>/SKILL.md`：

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

在聊天中输入 `/skill project:api-design 设计分页接口`，或让模型按系统索引调用 `Skill`（`{"name":"project:api-design"}`）。同名时用 `builtin:`、`user:` 或 `project:` 指定来源；模型索引只列已发现来源的名字 + 描述，未传 `--trust-skills` 的项目目录不出现索引也不可加载。`--trust-skills` 与 `--root` 独立；授权技能不会自动提供文件工具；`/clear`、成功切换模型或恢复会话会撤销项目技能信任（内置/用户索引仍可用于普通聊天）；`--allow-edit` / `--allow-shell` 模式禁用模型技能索引与 `Skill` 工具，显式 `/skill` 仍报 `Skills unavailable ...`。

支持 YAML 头与静态 Markdown 正文。名称须匹配目录，限 1–64 个小写英文字母、数字、连字符，不能首尾连续使用连字符；描述最多 1024 字符；SKILL.md 至多 32 KiB、头部 8 KiB；`--ref` 只取同一技能的 `references/<name>.md`，最多 8 KiB；每个来源最多扫描 256 个直接条目，跳过损坏的技能，不跟随技能目录内链接，不执行脚本或模板。模型索引最多 4 KiB（超限截断并标 `[skill index truncated: shown/total entries]`）；`Skill` 结果最多 32 KiB（超限截断并标 `[skill truncated to 32 KiB]`），并继续受上下文预算截短；`/skills` 与 `/skill` 行为保持不变。对话记录保存原始 `/skill` 命令及模型答案，`Skill` 调用只保存工具名/简短结果摘要，答案可能复述技能内容。详见[45 · Skills 模型可发现](docs/45-skills-discoverable.md)与[技能设计与验收](docs/16-skills.md)。

### 项目 Hooks（v0.3）

`--trust-hooks DIR` 显式信任并加载 `DIR/.rcc/hooks.json`（UTF-8 严格 JSON，≤16 KiB，`.rcc` 与文件必须是非链接的真实目录/文件）；不传参数不会读取任何项目 hooks。配置示例：

```json
{
  "total_timeout_ms": 10000,
  "PreToolUse": [{"matcher": "Shell", "command": "python check.py", "timeout_ms": 1500}],
  "PostToolUse": [{"matcher": "*", "command": "python warn.py"}],
  "Stop": [{"command": "python stop-check.py"}],
  "UserPromptSubmit": [{"command": "python check-prompt.py"}]
}
```

- `matcher` 可省略或为 `*`（匹配所有工具），也可精确匹配 `Read` / `Glob` / `Grep` / `Edit` / `Write` / `Shell` / `Subagent` / `Skill` / `Mcp`；`Stop` 与 `UserPromptSubmit` 只接受省略或 `*`。每类最多 16 条、总计最多 32 条；`command` 非空、≤4096 字节、无 NUL；`timeout_ms` 可省略（默认 5000 ms），必须是 `100..=30000` 的整数；顶层 `total_timeout_ms` 可省略，提供时必须是 `100..=300000` 的整数，否则启动拒绝（`Invalid hook total timeout`）。
- 执行：在 `DIR` 下串行运行命令，默认超时 **5 s**（可按 hook 用 `timeout_ms` 调整为 100..30000 ms），stdout/stderr 各最多保留 **32 KiB**，stdout+stderr 合并读取上限 **4 MiB**（超过即终止进程树并返回 `hook output exceeded 4 MiB`）；超时/取消会结束进程树。若配置了顶层 `total_timeout_ms`，同一用户问题内的全部 hook 事件（Pre/Post/Stop/UserPromptSubmit）与同批多个调用共享一个预算：只按 hook 进程实际运行时长扣减（模型请求、工具执行与事件间空闲不计入），每个 hook 超时取 `min(单 hook timeout, 剩余预算)`，耗尽即返回 `hook chain total timeout exceeded`（Pre/Stop fail-closed，Post 只告警一条并停止该 tool 后续 Post hook）。事件 JSON 写入**子进程 stdin**（字段上限 3800 字符，整体 ≤16 KiB，读完 EOF）；同时保留环境变量 `RCC_HOOK_EVENT`、`RCC_HOOK_TOOL`、`RCC_HOOK_PAYLOAD`（`RCC_HOOK_PAYLOAD` 仍截断到 1024 字符以兼容旧脚本，超限时末尾带 `…[truncated]` 标记）。命令以当前用户权限运行，无沙箱。
- 输出协议（stdout）：空或 `{"decision":"allow"}` 允许；`{"decision":"block","reason":"..."}` 阻断。`PreToolUse`、`Stop` 与 `UserPromptSubmit` 对非零退出、超时、启动失败、输出截断或非法 JSON 一律 **fail-closed** 视为阻断。
- `PreToolUse` **输入改写**：`allow` 时可带 `"updated_input": {...}`（同一工具的参数对象，不是工具名；`Mcp` 为 arguments 对象）。多个匹配 hook 按顺序执行：每个 hook 的 stdin/环境变量事件携带此前改写后经 `hook_input` 规范化的输入；每个 `updated_input` 在交给下一个 hook 前先按原工具名用 `tools::parse` 与 `hook_input` 规范化，**后一个有效改写继续生效（链式）**；中间非法立即失败闭合，后续匹配 hook 不再运行，该调用及同批其它调用都不执行（`Hook blocked: invalid updated_input` / `batch skipped`），不进入权限/审计/审批/执行或拒绝计数。整条链无阻断后将最后一个有效改写重解析进 `effective`，再进入权限 `precheck`、审计、审批与执行，因此不能绕过授权；`PostToolUse`/`Stop` 的 `updated_input` 被忽略，`block` 优先且不改写；模型历史仍保留原始调用参数。
- `PreToolUse`：工具批执行前逐调用检查；任一调用被阻断/失败则**整批都不执行**，被阻断调用返回 `Hook blocked: <reason>`，同批其它调用返回 `Hook blocked: batch skipped ...`；不进入权限/审批步骤，也不计入连续拒绝计数。
- `PostToolUse`：工具批执行后对每个调用运行，只向 stderr 打印 `Hook warning: ...`（支持 `{"warning":"..."}`、非零退出、超时或异常输出），不改变工具结果；任务取消后跳过。
- `Stop`：模型给出最终答案后运行；阻断/失败时保留该答案并追加内部 `Meta` 消息（发给模型为 `[rcc-hook] Stop hook blocked the previous answer: ...`），在同一个 8 轮预算内继续请求；预算耗尽则以 Limit 结束且不保存该轮对话。允许时正常输出并保存最终答案。
- `UserPromptSubmit`：模型请求前运行一次；事件 JSON 为 `{"event":"UserPromptSubmit","prompt":"..."}`（无 `tool` 字段，stdin 字段上限 3800 字符、env 1024 字符截断）；空/`allow` 放行，`block`/错误/超时/非法输出 fail-closed 拒绝本次输入，不发起模型请求也不保存本轮；`-p` 打印 `Hook blocked: <reason>` 并以 2 退出，`chat` 打印同一原因加 `; turn not saved` 后继续。只支持放行/拒绝，不改写提示词、不把 stdout 作为附加上下文，`updated_input` 被忽略。
- 边界：仍仅四个事件，不支持异步 hooks、跨批次总预算或 UI 开关；stdin 字段超过 3800 字符、环境变量 payload 超过 1024 字符时会截断并在末尾追加 `…[truncated]` 标记（总长度仍不超上限，恰好等于上限不加标记；见 [65](docs/65-hooks-truncation-marker.md)）；`PreToolUse` 失败关闭会连同批内其它只读调用一起跳过且同步执行，Ctrl+C 需等当前 hook 批次/单 hook 超时或链预算结束；多个改写已按顺序链式传递规范化输入（`0.3.56`），但无冲突检测/合并，后一个有效改写覆盖前一个，同批多调用各自独立起点；`--trust-hooks` 不持久化，`/clear`、成功 `/model` 切换、`/resume` 会撤销；不能与 `--resume` 同用。详见 [26 · Hooks v0](docs/26-hooks-v0.md)、[32 · Hooks stdin 与超时](docs/32-hooks-stdin-timeout.md)、[36 · PreToolUse 输入改写](docs/36-hook-input-rewrite.md)、[38 · Hooks 链总时长预算](docs/38-hook-total-timeout.md) 与 [HOOK-02](docs/OPEN-ITEMS.md)。

### 只读同步子代理（v0）

`Subagent` 默认关闭；只在 `--root DIR` 加 `--share-project` 或 `--allow-read FILE`（只读父授权）且显式传 `--allow-subagent` 时暴露，与 `--allow-edit` / `--allow-shell` 互斥。调用必须单条提交：

```powershell
.\target\release\rcc.exe -p "总结 a.txt 的要点" --root . --allow-read a.txt --allow-subagent
```

- 参数为 `prompt`（严格 JSON，非空、≤4096 字节、无 NUL）与可选 `description`（trim 后非空、≤120 Unicode 字符、无控制字符，仅在 Ask 审批预览显示，不进入子代理上下文）；工具结果返回子代理最终摘要，最多 **8 KiB**（UTF-8 字节边界截断，超出追加 `[subagent summary truncated to 8 KiB]`）。
- 子代理在**独立上下文**中运行内层 `try_run`（固定 4 轮），仅注入 `prompt`（`0.3.57` 起子注册表继承父会话已加载的 `RCC.md` 项目偏好，子请求开头带同一份 `Project preferences from RCC.md` 消息；父未加载或 `RCC_NO_RCC=1` 时仍只有 `prompt`）；不读取父会话历史/技能索引，不写会话文件，不运行项目 Hooks；子注册表由父 `readonly_child` 派生：共享父已授权只读文件快照，只允许父策略为 `Allow` 的 `Read`/`Glob`/`Grep`，`Edit`/`Write`/`Shell`/`Subagent` 全部拒绝（不开放写、Shell、递归子代理、后台或 worktree）。
- 子代理使用同一 provider/model 端点，子请求不发流式预览但 token 与缺失计数计入父 `/usage`；外层 PreToolUse/PostToolUse Hook 只看到 `Subagent` 调用本身；内层 `Stop` Hook 不运行（外层 Stop 仍照常）。Ctrl+C/ESC 取消子模型请求并置位外层停止标志；子只读搜索进行中取消在下一检查点生效。
- 子代理不是 OS 隔离环境；每次调用会克隆父只读快照（大项目有内存复制成本），且最多触发 4 次子模型请求，按实际请求计费。详见 [27 · 只读同步子代理](docs/27-subagent-v0.md) 与 [SUBAGENT-01](docs/OPEN-ITEMS.md)。

### 终端内联编辑与流式预览

- 内联编辑：`editor.rs` 以 UTF-8 字节下标 + 字素簇移动（`unicode-segmentation`）并按显示宽度（`unicode-width`）裁剪长行；历史来自已完成问答；Tab 补全 `/` 命令；`\` 行尾续行；Windows 用 F2 显式多行粘贴；raw mode 由 `Raw` 的 `Drop` 保证恢复。
- 流式预览：`terminal.rs::Live` 是 SSE 文本的 Markdown 状态机：只在行首识别 ``` 围栏与 `#` 标题，对代码内关键字着色；仅在输出为终端且未设 `NO_COLOR` 时着色；失败时标 `[incomplete preview]`；未完成的回答不写入会话。
- 工具进度与状态行写 stderr；`RCC_LOG` 控制级别（quiet / normal / trace）；`events::Sink` 只输出事件名与状态，不打印参数和正文。

### MCP 进程与 stdio 协议

- `mcp/mod.rs` 用官方 `rmcp 3.17.1` 的 `client` + `transport-async-rw`；CLI 支持 `memory`（进程内 mock）与 `stdio`（`tokio::process` 子进程、stdin/stdout 管道、stderr 后台采集前 1 KiB + 后 1 KiB，仅在协议错误、调用失败、超时或取消时输出净化后的 ≤512 字符 `MCP stderr:` 诊断（超长时保留前 256 + ` ... ` + 后 253 字符，见 [63](docs/63-mcp-stderr-head-tail.md) / [64](docs/64-mcp-stderr-timeout.md)）、`kill_on_drop`），不连接 HTTP/SSE。
- 配置（≤16 KiB，1–8 个 server，JSON 严格字段）：`name`（1–24 位小写字母数字与 `-`、不重复）、`mode`（`discover` / `initialize`）、`transport`（`memory` 或 `stdio`）、`timeout_ms`（10..30000）；`memory` 可用 `delay_ms`（≤30000）且禁止进程字段；`stdio` 必填 `command`（≤4096 字节）、可选 `args`（≤32 个、每个 ≤4096 字节）与 `cwd`，`delay_ms` 必须为 0。
- 生命周期：`discover` 使用 2026-07-28 版本并带每请求 `_meta`；`initialize` 使用 2025-11-25 版本并要求 `notifications/initialized`。两者都校验协议版本与 `tools` 能力，`tools/list` 最多 8 页、合并后 ≤64 个且名字唯一、`schema.type == "object"`、单个 schema ≤16 KiB。
- 每次 `call` 先显示参数预览与六位码，经 `approval::confirm` 才发出 `tools/call`；Agent 中 `Kind::Mcp` 为 Ask 权限、单调用且计入 `side_effecting`。结果截断到 16 KiB；等待都包了 `tokio::select!{ biased; ctrl_c; timeout }`；超时/取消后等待 50 ms 刷出 `notifications/cancelled` 再清理进程树。配置与工具名转换（`mcp__server__tool`）见[第 201–220 轮记录](docs/18-mcp.md)与 [28 · MCP stdio](docs/28-mcp-stdio.md)。

---

## 已知限制

| 限制 | 影响 | 说明 |
|---|---|---|
| **Shell v0 默认无沙箱且只支持前台单命令** | 默认命令以当前用户权限执行，可访问授权 root 之外的路径与网络；`--sandbox` 提供 Windows Job Object 资源隔离加 Low 完整性写隔离，或 Linux Landlock 写隔离（`TMPDIR` 指进 root；无网络/读隔离/seccomp、macOS 沙箱；Windows 下 msys/Cygwin 程序不能运行、HKCU 写入被拒）；一次只能审批/执行一条命令，无后台、无流式输出、不交互（`0.3.59` 起可一次性提供可选 `stdin` 文本，`--sandbox` 下不支持） | `--allow-shell` 与文件授权互斥；每流仅保留 32 KiB 输出、stdout+stderr 合并读取超过 4 MiB 即终止进程树并失败（[94](docs/94-shell-output-cap.md)），超时/取消结束进程树但不回滚已发生的副作用；见 [SH-01](docs/OPEN-ITEMS.md)、[22 · Shell v0](docs/22-shell-v0.md)、[69 · Shell 沙箱](docs/69-shell-sandbox.md)、[70 · 低完整性写隔离](docs/70-low-integrity-sandbox.md)、[71 · Linux 沙箱临时目录](docs/71-linux-sandbox-tmpdir.md) 与 [100 · Shell 可选 stdin](docs/100-shell-stdin.md) |
| **Hooks v0.3 四事件且需显式信任** | 配置命令以当前用户权限在可信目录执行，无沙箱；事件 JSON 通过 stdin 提供（字段最多 3800 字符、整体 ≤16 KiB），环境变量 `RCC_HOOK_PAYLOAD` 仍截断 1024 字符，超限字段末尾带 `…[truncated]` 标记；单 hook `timeout_ms` 100..30000，默认 5 s；可选顶层 `total_timeout_ms` 100..300000 在同一用户问题内跨全部 hook 事件与同批多调用共享，只按 hook 实际运行时长扣减；不支持异步 hooks 或 UI 开关；`PreToolUse` 失败关闭会跳过整批且同步执行，Ctrl+C 需等当前批次/单 hook 超时或链预算；输入改写仅 PreToolUse、同工具，多个改写按顺序传递前一步规范化输入；中间非法立即整批阻断且后续 hook 不再运行，无冲突检测且同批多调用不共享改写链 | 仅 `--trust-hooks DIR` 生效、配置严格校验；`UserPromptSubmit` 在模型请求前失败关闭且只放行/拒绝（不改写/不附加上下文）；块内调用整批不执行；Post 只告警；Stop 通过 meta 消息在 8 轮预算内重试；改写后重新走权限/审计/审批；见 [HOOK-02](docs/OPEN-ITEMS.md)、[26](docs/26-hooks-v0.md)、[32](docs/32-hooks-stdin-timeout.md)、[36](docs/36-hook-input-rewrite.md) 与 [38](docs/38-hook-total-timeout.md) |
| **子代理 v0 只读同步且有预算** | 固定内层 4 轮；克隆父只读快照（内存复制）；子请求 token 与缺失计数计入父 `/usage`，但无流式预览、不注入技能索引（`RCC.md` 项目偏好自 `0.3.57` 起继承）、不开放 `Skill`/MCP、不跑项目 Hooks、不拆分输入/输出 token；不支持后台/异步/并发/worktree/模型或工具子集选择/结构化返回；仅工具级只读约束而非 OS 隔离 | `--allow-subagent` + 只读授权才暴露；子注册表只读三工具、无写/Shell/Skill/递归；摘要 ≤8 KiB；见 [SUBAGENT-01](docs/OPEN-ITEMS.md) 与 [27 · 只读同步子代理](docs/27-subagent-v0.md) |
| **真实模型只验收了第三方中转（One-API 兼容）端点** | 其余供应商未验证 | `0.3.27` 用 `scripts/accept_real.py` 对第三方中转（One-API 兼容）端点（`gpt-6-astra`）全量 **11/11** 通过（R1–R11，含 R9/R10/R11；`0.3.0`/`0.3.2` 曾 8/8），见 [REL-01](docs/OPEN-ITEMS.md)；Anthropic 协议经同类端点亦 11/11，见 [03](docs/03-acceptance.md)；真实模型验收受外部条件阻塞（HTTP 429/403），凭据与采购信息不入库；工程回归仍全部回环模拟；只支持普通文本与客户端工具块 |
| **Windows x64 本机验收；Linux/macOS 仅 CI 验证** | 本地桌面/ConPTY 与 Gitee CI 未覆盖 | Windows x86_64 MSVC 本机验收；`0.3.26` 起 GitHub Actions 在 Ubuntu/macOS 跑通 `scripts/verify.py`（`0.3.30` 当时 229 tests：Ubuntu 跳过 6 个 Windows 专属用例、macOS 跳过 7 个，其中含 [75](docs/75-windows-console-window.md) 新增的 2 条控制台窗口用例，macOS 另跳过 Shell 沙箱的拒绝路径；Ubuntu 覆盖率 8663/9378 = 92.38%），见 [67](docs/67-github-actions-matrix.md)；Shell Unix 分支在 CI 用 SIGINT 验证；Gitee CI 结果仍未核对（REL-01） |
| **MCP stdio v0 每次新建子进程且仅 stdio 传输** | Agent `--mcp-config` 启动/调用会以当前用户权限启动配置中的命令（无沙箱；stderr 后台采集前 1 KiB + 后 1 KiB，仅协议错误/调用失败/超时/取消时输出 ≤512 字符净化摘要）；每次 list/call 各启动一次子进程，无连接复用；不支持 HTTP/SSE、resources/prompts/tasks、OAuth；增强终端中 `Bridge::call` 的初始化握手、工具列表与工具调用均响应 ESC（0.3.49，CLI/启动发现/非 TTY 仍只监听 Ctrl+C 与 timeout；握手/列表取消不发送 `notifications/cancelled`）；结果截断前整包读入内存 | `--mcp-config FILE` 仅接受 stdio 配置，支持 `tools/list` 外部 schema 校验、`Kind::Mcp` Ask + 六位确认、16 KiB 结果预算、超时/取消发送 `notifications/cancelled`；见 [MCP-02](docs/OPEN-ITEMS.md) 与 [28 · MCP stdio](docs/28-mcp-stdio.md) |
| **token 用量是本地估算** | `/usage`、`/context` 不是账单 | 按 UTF-8 字节近似（ASCII 约 3 字节/token，中文约 1 字/token）；不接真实 tokenizer；上报值与估算分开计 |
| **无自动重试** | HTTP 非 2xx、超时、断流直接失败 | 错误只显示状态码与排查方向，不输出响应体 |
| **编辑提交存在并发窗口** | 外部程序可能在最终检查与替换之间改动文件 | `commit.lock` 只协调同一用户状态目录的 RCC 进程；不保证 ACL、扩展属性、硬链接与断电 |
| **会话与检查点为明文** | 可能包含代码与私密信息 | 位于 `%LOCALAPPDATA%\.rcc\`（或 `$HOME/.rcc/`），不自动过期，需手动清理（`/sessions prune KEEP --older-than DAYS` 可按龄筛选，见 [87](docs/87-session-prune-older-than.md)）；`/save PATH` 写出的快照同样是任意位置的明文 JSONL，不自动过期，需手动删除 |
| **模型技能发现有范围与预算** | 普通聊天/只读/MCP/子代理父模式才有索引与 `Skill`；项目技能需 `--trust-skills DIR`（未信任不出现索引）；`--allow-edit`/`--allow-shell` 下模型技能关闭；索引 ≤4 KiB、单条描述展示 ≤512 字节、正文结果 ≤32 KiB，再受上下文预算截短；`Skill` 只加载正文不加载 `references`、不执行脚本；子代理内不开放（同 MCP） | 模型调用 `Skill` 是只读工具调用（Allow，不需要六位确认），结果带 `It grants no additional permissions`；`/skills`/`/skill` 保持旧行为；见 [45](docs/45-skills-discoverable.md) |
| **`--root` 会自动把 `RCC.md` 发给模型** | 内容对外发送 | `--root DIR` 自动读取根目录 `RCC.md`（非链接/重解析点的 UTF-8 普通文件，1..16384 字节，拒绝 NUL）；`RCC_NO_RCC=1` 关闭；每次新问题重读；不向上查找；非法文件/根目录在联网前退出码 2；`rcc chat --root DIR` 不附任何工具授权时只开放空工具聊天（直接 `rcc --root DIR` 打印 USAGE 并退出码 2）；`/clear`、成功 `/model`、`/resume` 会清除 `--root`；详见 [44](docs/44-rcc-md-default.md) |
| **写操作只支持单调用轮** | 一次只能审批一个 Edit/Write/Shell | 含写工具或 Shell 的批次要求 `calls.len()==1`，否则整批拒绝；最后一轮的副作用工具返回 `BudgetExhausted` |
| **权限规则 v1 仍有作用域与来源边界** | `Read` 路径 deny 会自动过滤 `Glob`/`Grep` 候选路径（仅传播 Deny；搜索工具自身 deny/allow 规则仍生效）；`Shell` 不解析 shell 语法，`echo *` 可匹配链式命令；`Mcp` 规则匹配工具名、可带 `arguments` 按参数约束（全部列出参数命中才算命中，审计不记参数）；规则 `allow` 会跳过对应 Edit/Write/Shell/Mcp 的六位确认（仍显示预览）；`Subagent` 的 `ask` 命中时先显示有界 prompt 预览再要求六位确认（拒绝返回 `Declined` 且不启动子代理，默认 `--allow-subagent` 仍不询问）；`Read` 的 `ask`（`0.3.60` 起）命中时读取前打印 `READ <path>` 再六位确认（拒绝返回 `Declined` 且不读）；用户级规则可用 `RCC_NO_USER_RULES=1` 禁用；审计记录调用级 precheck（含 `rule_source`/`rule_match`/`rule_matches`——`rule_matches` 按加载顺序列出全部命中目标规则，无命中为 `[]`，`Glob`/`Grep` 调用级为空数组）与 result（`status`/`approval`，失败调用另带截断 256 字符的 `message`，`denied` 另带封闭 `reason` 六分类），支持 `<FILE>.lock` 侧车锁、`RCC_AUDIT_ROTATE_BYTES` 轮转与 `RCC_AUDIT_ROTATE_GENERATIONS=1..=16` 多代备份（缺省单备份，不含 `Mcp` 参数） | `--rules FILE`、`--trust-rules DIR` 与 `~/.rcc/rules.json` 均严格校验（≤16 KiB、1..64 条），CLI 授权是硬下限且 Deny 优先；`Glob`/`Grep` 逐实际候选路径过滤（Allow 规则存在时充当白名单）；`Glob`/`Grep`/`Skill` 仍不支持 `ask`（`Read` 自 `0.3.60` 起支持，确认阻塞且按调用顺序串行）；隐式项目发现仅 deny-only（`--root` 自动发现 `.rcc/rules.json`，allow/ask 须显式信任）；支持同一问题内精确调用级 `allow-always` 交互记忆（确认码后加 `!`；首次 Always 记 `confirm`、后续命中记 `remembered`，当次 Once 不记忆，新问题/新进程重置，不落盘、不写规则，不能越过 Deny/CLI 下限/连续拒绝/审计写失败）；预检审计写失败闭合，结果审计写失败仅告警；见 [PERM-03](docs/OPEN-ITEMS.md)、[29](docs/29-permission-rules.md)、[30](docs/30-permission-path-filter.md)、[31](docs/31-project-rules.md)、[33](docs/33-user-rules.md)、[35](docs/35-rules-audit.md) 与 [56](docs/56-permission-result-audit.md) |
| **取消有边界** | 写入提交开始后不可抢占；非 TTY 审批阻塞读与 Edit apply 等同步步骤期间到达的 Ctrl+C 会锁存到下一个 await 生效（退出码 130）；增强终端中审批与只读批可即时取消 | 见 [82 取消竞态专测](docs/82-cancel-race-tests.md) |
| **增强输入有 64 KiB 上限** | F2 模式把从进入 F2 起的输入视为一笔粘贴：任一插入使 UTF-8 总字节超过 65536 时整笔恢复为进入前草稿，溢出期间忽略插入直到 Enter 清掉提示（不换行）；非 F2 括号粘贴仍只拒绝超限的粘贴块并保留草稿 | 见 [89 F2 粘贴超限整笔回滚](docs/89-f2-paste-overflow.md)；中文输入法、窄屏与跨终端显示仍未实机验收（TERM-01） |
| **许可证：MIT OR Apache-2.0** | 可再分发/商用，需保留版权与许可声明 | 使用者任选其一：见 [LICENSE-MIT](LICENSE-MIT) 与 [LICENSE-APACHE](LICENSE-APACHE)；第三方依赖声明见 [THIRD-PARTY.md](THIRD-PARTY.md)（`scripts/third_party.py` 依 `Cargo.lock` 生成，196 个 crate 的许可正文已全文收录） |

---

## 配置参考

### 环境变量

| 变量 | 说明 | 默认值 |
|---|---|---|
| `RCC_PROVIDER` | 协议选择：`openai` / `anthropic`，或 `协议:模型ID` 覆盖模型 | `openai` |
| `OPENAI_API_KEY` | OpenAI 协议密钥（必填，全 ASCII 可见字符） | — |
| `OPENAI_MODEL` | OpenAI 模型 ID | — |
| `OPENAI_BASE_URL` | OpenAI 服务地址（HTTPS 或回环 HTTP） | `https://api.openai.com/v1` |
| `ANTHROPIC_API_KEY` | Anthropic 协议密钥（必填） | — |
| `ANTHROPIC_MODEL` | Anthropic 模型 ID | — |
| `ANTHROPIC_BASE_URL` | Anthropic 服务地址 | `https://api.anthropic.com/v1` |
| `RCC_INCLUDE_USAGE` | OpenAI 请求 `stream_options.include_usage`：`0` 关 / `1` 开 | `1` |
| `RCC_CONTEXT_TOKENS` | 上下文窗口估算（1024–2000000） | `65536` |
| `RCC_NO_RCC` | `1` 关闭 `--root` 下 `RCC.md` 自动注入；`0` 或未设置为开启；其他值退出码 2 | 未设置（开启） |
| `RCC_NO_USER_RULES` | `1` 跳过用户级 `~/.rcc/rules.json`（不访问/校验该文件）；`0` 或未设置为开启；其他值联网前退出码 2 | 未设置（开启） |
| `RCC_NO_PROJECT_RULES` | `--root` 的隐式项目规则发现：`1` 跳过 `DIR/.rcc/rules.json`；`0` 或未设置为开启；其他值联网前退出码 2 | 未设置（开启） |
| `RCC_AUDIT_ROTATE_BYTES` | `--rules-audit FILE` 按大小轮转：写入前若会超过该字节数，先把 `FILE` 轮转为 `FILE.1`（单备份）；取值 `1024..=1073741824`，`0` 关闭；其他值联网前退出码 2 | 未设置（关闭） |
| `RCC_AUDIT_ROTATE_GENERATIONS` | `--rules-audit FILE` 轮转时保留的编号备份数 `FILE.1..FILE.N`：`1..=16`；轮转前预校验全部备份槽；其他值联网前退出码 2 | `1` |
| `RCC_TIMEOUT_SECONDS` | 单次模型请求超时秒数（1–600） | `90` |
| `RCC_LOG` | 诊断级别：`quiet` / `normal` / `trace` | `normal` |
| `NO_COLOR` | 关闭终端着色（标准环境变量） | 未设置（有色） |
| `TERM` | 终端类型；`dumb` 时禁用增强输入与着色 | 系统默认 |
| `RCC_MIN_LINES` | `scripts/coverage.py` 行覆盖率门槛（0–100） | `85` |
| `RCC_COVERAGE_PTY` | `=1` 时把 ConPTY 交互脚本计入 LLVM 覆盖 | 未设置 |
| `RCC_TEST_RELEASE` | `=1` 时 Python 端到端测试改测 release 程序 | `0`（debug） |
| `LOCALAPPDATA` / `HOME` | 状态目录根（会话、检查点、技能） | 系统默认 |

### 目录与文件

| 路径 | 内容 |
|---|---|
| `%LOCALAPPDATA%\.rcc\sessions\<id>.jsonl` / `<id>.lock`（非 Windows `$HOME/.rcc/sessions`） | 会话日志（meta + 每对问答，明文）；单日志 ≤16 MiB、每会话 ≤100,000 对；`/save PATH` 快照可写到任意路径（侧车锁 `<PATH>.lock`，不进 `/sessions`、不被 `prune` 清理） |
| `%LOCALAPPDATA%\.rcc\checkpoints\rcc-<...>` | 编辑检查点（修改前后明文，20 位编号 `rcc-` + 16 位字母数字） |
| `%LOCALAPPDATA%\.rcc\commit.lock` | 提交阶段串行化锁（可保留，程序运行时不要删除） |
| `%LOCALAPPDATA%\.rcc\skills\<name>\SKILL.md` | 用户技能（`references/*.md` 为可选参考资料） |
| `%LOCALAPPDATA%\.rcc\rules.json`（非 Windows `$HOME/.rcc/rules.json`） | 用户级权限规则（存在即自动加载；≤16 KiB、1..64 条；缺失视为无规则；非法/链接/超限启动失败） |
| `<DIR>/.rcc/skills/<name>/SKILL.md` | 项目技能（需 `--trust-skills DIR`；未信任时不出现在模型索引） |
| `<DIR>/.rcc/hooks.json` | 项目事件钩子（需 `--trust-hooks DIR`；≤16 KiB；PreToolUse / PostToolUse / Stop / UserPromptSubmit；可选 `timeout_ms` 100..30000 与链总预算 `total_timeout_ms` 100..300000） |
| `<DIR>/.rcc/rules.json` | 项目权限规则（`--trust-rules DIR` 显式信任（完整 allow/ask/deny 语义）；`--root` 下 deny-only 自动发现——allow/ask 启动即拒、`RCC_NO_PROJECT_RULES=1` 跳过；严格 JSON、≤16 KiB、1..64 条；与 `--rules FILE`、`~/.rcc/rules.json` 合并后取最严格结果） |
| `<DIR>/RCC.md` | 项目约定（`--root DIR` 且存在时自动加载，1..16384 字节 UTF-8 普通文件；`RCC_NO_RCC=1` 关闭；可与 `--allow-edit` 同用） |
| `examples/mcp-memory.json` | MCP 示例配置（程序内置默认与之相同） |
| `<root>/.rcc-sandbox-tmp` | `--allow-shell --sandbox` 下每个问题借出的临时目录：`TEMP` / `TMP` / `TMPDIR` 指向此处，问题结束即移除，残留目录复用；名字被普通文件占用时拒绝执行 |
| `--rules-audit FILE` 指定的路径 | 权限审计 JSONL（每次调用 precheck + result 两行；`status=failed` 的 result 另带 `message`，截 256 字符；`status=denied` 的 result 另带封闭 `reason` 六分类）；同目录 `<FILE>.lock` 侧车锁；`RCC_AUDIT_ROTATE_BYTES` 开启后轮转为 `<FILE>.1` |

### 退出码

| 退出码 | 含义 |
|---|---|
| 0 | 成功（含 `--help` / `--version`） |
| 2 | 参数 / 配置 / 授权错误；`doctor` 检查不通过；MCP 用法、配置或拒绝 |
| 3 | 协议错误（含空回答、未完成流、非法工具调用）；MCP 协议不匹配 |
| 4 | 预算、上下文或输出上限（含 `length` 截断） |
| 5 | HTTP / 超时 / 请求失败 / 流错误；MCP 超时或调用失败 |
| 130 | 被取消（Ctrl+C / ESC / MCP 取消） |

管道输入的 `chat` 在 EOF 或 `/exit` 时返回最后一次模型任务的状态；仅交互命令的错误不计入模型状态；`-p` 按单次任务返回。

---

## 架构概览

```
┌────────────────────────────────────────────────┐
│ src/main.rs  →  CLI 路由 / Engine / ask / 取消 │
│   demo · glob/grep · -p · chat · sessions ·    │
│   mcp · skills/skill · edit/write/restore      │
├────────────────────────────────────────────────┤
│ src/lib.rs  try_run（最多 8 轮）               │
│   整轮校验 → 派发工具 → 回填 Outcome → 下一轮  │
├────────────────────────────────────────────────┤
│ provider.rs → OpenAI SSE / Anthropic SSE       │
│   stream.rs · anthropic.rs · context.rs（预算）│
├────────────────────────────────────────────────┤
│ tools.rs  Read / Glob / Grep / Edit / Write /  │
│   Shell / Subagent / Skill                     │
│   shell.rs · sandbox.rs · files.rs · search.rs │
│   permissions.rs · hooks.rs · subagent.rs      │
│   edit.rs · approval.rs · session.rs           │
├────────────────────────────────────────────────┤
│ repl.rs · editor.rs · terminal.rs · skills.rs  │
│   events.rs · mcp/（rmcp client + mock）       │
└────────────────────────────────────────────────┘
```

更详细的模块职责与调用链走法见 [docs/19b-module-map.md](docs/19b-module-map.md)（刻意不写行号）；`0.2.0-dev.9` 基线的逐节带行号导读已降级为历史快照 [docs/19-source-guide.md](docs/19-source-guide.md)。

---

## 文档导航

**当前权威层（先看这一层）**

| 文档 | 说明 |
|---|---|
| [docs/README.md](docs/README.md) | **文档分层导航**：权威层 / 学习与设计 / 阶段记录 / 审查记录入口与维护规则 |
| [docs/19b-module-map.md](docs/19b-module-map.md) | **模块地图**：模块 → 一句话职责 → 关键符号（不写行号），附常量口径与主线符号走法 |
| [docs/19-source-guide.md](docs/19-source-guide.md) | 历史快照：`0.2.0-dev.9` 基线的带行号源码导读，行号已过期，仅作学习材料 |
| [docs/OPEN-ITEMS.md](docs/OPEN-ITEMS.md) | **当前未结事项唯一清单**（REL-01/02、FS-01、STORE-02、RUN-01、MCP-02、TERM-01、SH-01、PERM-03、CTX-01、HOOK-02、SUBAGENT-01） |
| [docs/QUALITY.md](docs/QUALITY.md) | 质量检查与发布约定（入口脚本、覆盖率门槛、打包） |
| [docs/03-acceptance.md](docs/03-acceptance.md) | 验收案例（A01–A12）与当前验收结论 |
| [docs/review/00-index.md](docs/review/00-index.md) | 代码审查与文档轮索引（01–99 专题与复核结论） |

**阶段记录与设计层**

- [docs/01-learning.md](docs/01-learning.md) — 从一次工具调用学习 Rust
- [docs/02-plan.md](docs/02-plan.md) — 分阶段实施计划（M0–M4 与执行状态）
- [docs/04-research.md](docs/04-research.md) — Java、Codex、Goose 源码比较
- [docs/05-srs.md](docs/05-srs.md) — M1 需求规格
- [docs/06-adr.md](docs/06-adr.md) — M1 架构决策记录
- [docs/07-m2.md](docs/07-m2.md) — M2 研究和验收合同
- [docs/08-rounds.md](docs/08-rounds.md) — M2 20 轮记录
- [docs/20-harness-study.md](docs/20-harness-study.md) — Harness 研读：Claude Code / OpenCode / yak harness 与 rcc 的对照
- [docs/21-harness-5-rounds.md](docs/21-harness-5-rounds.md) — Harness 五轮学习：从源码机制收敛到 rcc 决策与批次顺序
- [docs/22-shell-v0.md](docs/22-shell-v0.md) — M4 第一步/L1：Shell v0 授权、审批、超时与进程树清理
- [docs/23-permission-kernel.md](docs/23-permission-kernel.md) — L2：Allow/Ask/Deny 权限判定内核与连续拒绝计数
- [docs/29-permission-rules.md](docs/29-permission-rules.md) — `--rules FILE` 权限规则文件：参数级 glob、allow/deny、硬下限与审批跳过边界
- [docs/30-permission-path-filter.md](docs/30-permission-path-filter.md) — `Glob`/`Grep` 按实际候选文件路径过滤：Deny 隐藏、Allow 白名单与取消语义
- [docs/31-project-rules.md](docs/31-project-rules.md) — `--trust-rules DIR` 项目规则来源：`.rcc/rules.json` 安全加载、与 `--rules` 合并、聊天生命周期
- [docs/32-hooks-stdin-timeout.md](docs/32-hooks-stdin-timeout.md) — Hooks v0.2：stdin 事件 JSON（≤16 KiB）、环境变量兼容与单 hook `timeout_ms`
- [docs/33-user-rules.md](docs/33-user-rules.md) — 用户级权限规则：`~/.rcc/rules.json` 自动加载、缺失/非法边界与三来源合并
- [docs/34-session-save-fallback.md](docs/34-session-save-fallback.md) — 会话存储写失败降级：仅存储错误转内存继续、完整性错误保持退出码 2
- [docs/35-rules-audit.md](docs/35-rules-audit.md) — 权限审计日志 v0：`--rules-audit FILE` JSONL 决策记录与写失败闭合
- [docs/36-hook-input-rewrite.md](docs/36-hook-input-rewrite.md) — Hooks v0.3：`PreToolUse` `updated_input` 改写同一工具参数、重新授权与失败闭合
- [docs/37-subagent-usage.md](docs/37-subagent-usage.md) — 子代理 token 与缺失计数计入父 `/usage` 与持久化 Pair
- [docs/38-hook-total-timeout.md](docs/38-hook-total-timeout.md) — Hooks 链总时长预算：`total_timeout_ms` 封顶单次 Pre/Post/Stop 链与失败闭合语义
- [docs/39-session-save-retry.md](docs/39-session-save-retry.md) — 会话保存重试：`/save` 对降级会话新建或追加写回，成功恢复常规落盘
- [docs/40-rust-advantage.md](docs/40-rust-advantage.md) — Rust 版同机对照：启动 <1 ms、峰值 7.2 MB；搜索并行化由 `0.3.5` 兑现（4.13–4.55×），模型摘要 opt-in 由 `0.3.6` 落地
- [docs/41-roadmap.md](docs/41-roadmap.md) — 路线图：L8–L12 批次表、版本策略（0.4.0 / 1.0.0 触发条件）与明确不做
- [docs/42-compact-user-words.md](docs/42-compact-user-words.md) — 压缩摘录保真：`/compact` 用户原话逐字（≤256 token），答案仍截断；极小预算回退旧 cap 摘录
- [docs/43-tool-descriptions.md](docs/43-tool-descriptions.md) — L8：工具描述能力化（能力 / 何时用 / 怎么组合 / 注意事项），每条文案的代码出处核对表
- [docs/44-rcc-md-default.md](docs/44-rcc-md-default.md) — L9：`--root DIR` 下根目录 `RCC.md` 默认注入、`RCC_NO_RCC=1` 关闭、`/doctor` 显示来源与大小
- [docs/45-skills-discoverable.md](docs/45-skills-discoverable.md) — L10：模型可发现技能的索引与只读 `Skill` 工具按调用展开正文（≤32 KiB）、4 KiB 索引上限、编辑/Shell 关闭与子代理不开放
- [docs/46-search-parallel.md](docs/46-search-parallel.md) — L11：`WalkBuilder::build_parallel()` 并行扫描、分层 `.gitignore` 规则缓存、确定性排序、取消映射 `WalkState::Quit`、原子计数/预算与搜索/文件常量描述守卫
- [docs/47-cascade-compaction.md](docs/47-cascade-compaction.md) — L12：三级级联压缩（旧工具输出截短 → 本地模板摘录 → 显式 `/compact model` opt-in 模型摘要）、`Objective` 去留、输入/输出边界、失败回退与用量待记
- [docs/48-model-summary-merge.md](docs/48-model-summary-merge.md) — CTX-01 续：`/compact model` 已有摘要的增量合并（`Previous summary` + 新增旧 pair）、无新 pair 不调用、合并失败保留旧摘要、prompt 预算与 R10 真实用例（未实跑）
- [docs/49-model-summary-refresh.md](docs/49-model-summary-refresh.md) — CTX-01 续：`/compact model refresh` 显式刷新（失败保留旧摘要/无旧 pair 不调用）、`/context` 的 `summary_pairs/summary_tokens/summary_used` 可观测字段与 R11 真实用例（未实跑）
- [docs/50-state-checkpoint-durability.md](docs/50-state-checkpoint-durability.md) — FS-01 第一批：检查点 staging + `persist_noclobber` 原子发布、提交锁内清理遗留 `.rcc-stage-*`、强杀锁释放/只读目标/遗留 staging 回归
- [docs/51-session-export.md](docs/51-session-export.md) — STORE-02 第一批：`/export PATH` 把当前问答导出为 Markdown 新文件（`create_new` 拒绝覆盖/链接）、空路径/缺失父目录错误、`--no-save` 与降级会话可导出
- [docs/52-session-prune.md](docs/52-session-prune.md) — STORE-02 第二批：`/sessions prune KEEP` 手动清理当前目录旧会话，最近优先保留 KEEP、当前会话保护、删除前 `try_lock` 跳过忙碌、不删 `.lock`/检查点/其它目录
- [docs/53-mcp-stderr.md](docs/53-mcp-stderr.md) — MCP-02 第一批：stdio 子进程 stderr 后台采集 2 KiB 尾部、仅协议/调用失败时输出净化后的 ≤512 字符 `MCP stderr:` 诊断、成功路径不转发
- [docs/54-sessions-prune-cli.md](docs/54-sessions-prune-cli.md) — STORE-02 第三批：非交互 `rcc sessions prune KEEP`（0..=100000，复用 `session::prune`、忙碌跳过、不删 `.lock`/检查点/其它目录、非法参数退出码 2）
- [docs/55-user-rules-disable.md](docs/55-user-rules-disable.md) — PERM-03 第一批：`RCC_NO_USER_RULES` 禁用开关（`1` 跳过用户规则且不读取校验、`0`/缺省保持、其它值联网前退出码 2）
- [docs/56-permission-result-audit.md](docs/56-permission-result-audit.md) — PERM-03 第二批：`--rules-audit` 预检记录加 `phase=precheck`，`finish` 追加 `phase=result`（`status` 来自 Outcome：ok/denied/declined/failed/cancelled 等），结果写失败仅告警
- [docs/57-export-streaming.md](docs/57-export-streaming.md) — STORE-02 第四批：`/export` 改用 `BufWriter` 分段流式写出 Markdown，输出字节/`create_new` 防覆盖/错误清理不变
- [docs/58-rule-source-audit.md](docs/58-rule-source-audit.md) — PERM-03 第三批：`RuleSource` 来源标签、`explain_call` 返回命中规则、预检审计 `rule_source` / `rule_match` 与优先级边界
- [docs/59-sessions-prune-dry-run.md](docs/59-sessions-prune-dry-run.md) — STORE-02 第五批：`rcc sessions prune KEEP --dry-run` 计数预览、同口径忙碌跳过、不删文件
- [docs/60-interactive-prune-dry-run.md](docs/60-interactive-prune-dry-run.md) — STORE-02 第六批：交互 `/sessions prune KEEP --dry-run`、复用 `prune_dry_run` 与当前会话保护
- [docs/61-audit-rotation.md](docs/61-audit-rotation.md) — PERM-03 第四批：审计文件 `<FILE>.lock` 跨进程锁、`RCC_AUDIT_ROTATE_BYTES` 单备份轮转 `.1`、默认关闭
- [docs/62-approval-audit.md](docs/62-approval-audit.md) — PERM-03 第五批：结果记录 `approval`（`auto` / `confirm` / `none`）与 `pending_approval` FIFO 队列
- [docs/63-mcp-stderr-head-tail.md](docs/63-mcp-stderr-head-tail.md) — MCP-02 第二批：stderr 前 1 KiB + 后 1 KiB 捕获、输出前 256 + `...` + 后 253（≤512）
- [docs/64-mcp-stderr-timeout.md](docs/64-mcp-stderr-timeout.md) — MCP-02 第三批：`MCP stderr:` 输出条件扩展到 `Timeout` / `Cancelled`，`Declined` / 成功仍不打印
- [docs/65-hooks-truncation-marker.md](docs/65-hooks-truncation-marker.md) — HOOK-02 第三批：hook payload 截断时追加 `…[truncated]`，env 1024 / stdin 3800 共用
- [docs/66-read-deny-filter-search.md](docs/66-read-deny-filter-search.md) — PERM-03 第六批：`Read` 的 Deny 自动过滤 `Glob` / `Grep` 候选路径，`Read` 的 Allow 不充当白名单
- [docs/67-github-actions-matrix.md](docs/67-github-actions-matrix.md) — REL-01 跨平台验证基座：GitHub Actions Ubuntu/macOS 矩阵、`verify.py` + Ubuntu coverage、`close_stdin` 修复
- [docs/68-real-acceptance-rerun.md](docs/68-real-acceptance-rerun.md) — REL-01 真实模型验收重跑：第三方中转（One-API 兼容）端点 OpenAI 兼容协议 R1–R11 全量 11/11 与密钥脱敏
- [docs/69-shell-sandbox.md](docs/69-shell-sandbox.md) — SH-01 Shell 沙箱第一批：`--sandbox`、Windows Job Object、Linux Landlock 写隔离、平台边界
- [docs/70-low-integrity-sandbox.md](docs/70-low-integrity-sandbox.md) — SH-01 Shell 沙箱第二批：Windows Low 完整性写隔离（受限令牌 + `CreateProcessAsUserW`、root 标签降 / 还原、`TEMP` 重定向）
- [docs/71-linux-sandbox-tmpdir.md](docs/71-linux-sandbox-tmpdir.md) — SH-01 Shell 沙箱第三批：Linux 沙箱临时目录（平台无关 `Guard`、`TMPDIR` / `TMP` / `TEMP` 指进 root）、容器实测与未实测项
- [docs/24-context-hints-template.md](docs/24-context-hints-template.md) — L3：`/context` 百分比预警与结构化本地压缩模板
- [docs/25-session-metadata.md](docs/25-session-metadata.md) — L4/STORE-01：Pair 可选元数据（tools / result_summary / compressed）与清理策略
- [docs/26-hooks-v0.md](docs/26-hooks-v0.md) — L5：Hooks v0（PreToolUse / PostToolUse / Stop、显式信任、5 s / 32 KiB、fail-closed 与 meta 重试）
- [docs/27-subagent-v0.md](docs/27-subagent-v0.md) — L6：只读同步子代理（`Subagent`、`--allow-subagent`、独立上下文、8 KiB 摘要与边界）
- [docs/28-mcp-stdio.md](docs/28-mcp-stdio.md) — L7：MCP stdio 传输、Agent 动态工具注册（`--mcp-config`）、六位审批、16 KiB 结果预算与远端取消
- 阶段记录：[09-search](docs/09-search.md) · [10-edit](docs/10-edit.md) · [11-session](docs/11-session.md) · [12-quality](docs/12-quality.md) · [13-terminal](docs/13-terminal.md) · [14-context](docs/14-context.md) · [15-providers](docs/15-providers.md) · [16-skills](docs/16-skills.md) · [17-reliability](docs/17-reliability.md) · [18-mcp](docs/18-mcp.md)

**三批代码审查（`docs/review/`）**

| 批次 | 专题 | 索引 |
|---|---|---|
| 第一批 `0.2.0-dev.6` | 01 循环 · 02 文件/会话 · 03 协议/终端 · 04 内存 · 05 并发 · 06 预算 · 07 测试 · 08 架构/发布 | [00-index](docs/review/00-index.md) |
| 第二批 `0.2.0-dev.7` | 09 文件提交 · 10 恢复 · 11 取消 · 12 会话压力 · 13 协议 · 14 架构 · 15 变异 · 16 发布 | [00-index](docs/review/00-index.md) |
| 第三批 `0.2.0-dev.8` | 17 上下文 · 18 会话 · 19 流 · 20 编辑 · 21 工具 · 22 审批 · 23 驻留 · 24 发布 | [00-index](docs/review/00-index.md) |

**逐版本复核（`docs/review/`，`0.2.0-dev.9` 起，按版本升序）**

- 文档轮（`0.2.0-dev.9`）：[25 文档与 README 复核](docs/review/25-doc-round.md) — README 重构与源码导读的改前 / 改后 review 记录。
- Shell v0（`0.2.1`）：[26 Shell v0 复核](docs/review/26-shell-v0.md) — 改前风险清单与改后修复记录（Windows 引号 / 取消控制台 / 审批取消映射）。
- 权限判定内核（`0.2.2`）：[27 权限判定内核复核](docs/review/27-permission-kernel.md) — 规则优先级、CLI flag 等值翻译、拒绝计数与单入口改前 / 改后复核。
- 上下文预警与模板（`0.2.3`）：[28 上下文预警与结构化压缩模板复核](docs/review/28-context-hints-template.md) — 60%/80% 提示、七字段本地摘录模板与自适应预算的改前 / 改后复核。
- 会话元数据（`0.2.4`）：[29 Pair 可选元数据复核](docs/review/29-session-metadata.md) — 兼容字段、空字段省略与清理策略的改前 / 改后复核。
- Hooks v0（`0.2.5`）：[30 Hooks v0 复核](docs/review/30-hooks-v0.md) — 显式信任、配置校验、Pre 失败关闭、Post 告警与 Stop meta 重试的改前 / 改后复核。
- 只读子代理（`0.2.6`）：[31 只读同步子代理复核](docs/review/31-subagent-v0.md) — 默认关闭、子只读注册表、独立上下文、8 KiB 摘要与不可递归/预算边界的改前 / 改后复核。
- MCP stdio（`0.2.7`）：[32 MCP stdio 与动态工具复核](docs/review/32-mcp-stdio.md) — stdio 传输、外部 schema 校验、Agent 动态注册与审批、16 KiB 结果预算与远端取消通知的改前 / 改后复核。
- 权限规则文件（`0.2.8`）：[33 权限规则文件复核](docs/review/33-permission-rules.md) — 参数级 glob、CLI 硬下限、Deny 优先、Edit/Write/Shell/Mcp 跳过审批与子代理继承的改前 / 改后复核。
- 搜索路径过滤（`0.2.9`）：[34 权限规则按实际文件过滤搜索复核](docs/review/34-permission-path-filter.md) — `Glob`/`Grep` 逐候选路径过滤、Allow 白名单、取消检查与只读继承的改前 / 改后复核。
- 项目规则信任（`0.2.10`）：[35 项目权限规则文件复核](docs/review/35-project-rules.md) — `.rcc/rules.json` 安全加载、显式 `--trust-rules`、合并最严格优先与聊天撤销的改前 / 改后复核。
- Hooks stdin 与超时（`0.2.11`）：[36 Hooks stdin 事件与单 hook 超时复核](docs/review/36-hooks-stdin-timeout.md) — stdin JSON 有界传递、环境变量兼容、写线程/进程树清理与 `timeout_ms` 范围校验的改前 / 改后复核。
- 用户级规则（`0.2.12`）：[37 用户级权限规则文件复核](docs/review/37-user-rules.md) — `~/.rcc/rules.json` 自动加载、缺失即空、链接/大小/JSON 校验与三来源合并的改前 / 改后复核。
- 会话保存降级（`0.2.13`）：[38 会话保存失败交互降级复核](docs/review/38-session-save-fallback.md) — 仅存储类错误降级内存继续、完整性错误保持 2、降级后不新建会话的改前 / 改后复核。
- 权限审计日志（`0.2.14`）：[39 权限审计日志复核](docs/review/39-rules-audit.md) — 每次 precheck 追加 JSONL、目标截断、启动路径校验与写失败闭合的改前 / 改后复核。
- PreToolUse 输入改写（`0.2.15`）：[40 PreToolUse 输入改写复核](docs/review/40-hook-input-rewrite.md) — 同工具 `updated_input` 解析、权限/审计后置、last-wins 与非法参数整批阻断的改前 / 改后复核。
- 子代理用量（`0.2.16`）：[41 子代理 token 计入父用量复核](docs/review/41-subagent-usage.md) — `Usage::merge` 饱和累加、子请求 token/缺失计数汇入父 `/usage` 且不覆盖父 `last` 的改前 / 改后复核。
- Hooks 链总预算（`0.2.17`）：[42 Hooks 链总时长预算复核](docs/review/42-hook-total-timeout.md) — `total_timeout_ms` 范围校验、单链剩余预算截短、Pre/Stop fail-closed 与 Post 单条告警停止链的改前 / 改后复核。
- 会话保存重试（`0.2.18`）：[43 会话保存重试复核](docs/review/43-session-save-retry.md) — 续写失败保留 `Log`、`persisted` 游标防重复、新建/追加两路径、部分成功推进与外改失败闭合的改前 / 改后复核。
- 压缩摘录保真（`0.3.1`）：[44 压缩摘录保真复核](docs/review/44-compact-user-words.md) — `Q` 优先脱离选择器 `cap`、超长粘贴仍界于 256、极小预算回退旧 `cap`、覆盖数不变、`Objective` 冗余转 L12 的改前 / 改后复核。
- 工具描述能力化（`0.3.2`）：[45 工具描述能力化复核](docs/review/45-tool-descriptions.md) — 七条描述逐条对照代码的事实核对（含一条核实后否决）、按授权模式实测的 token 增量、数字跟随常量守卫与“应用后必须重新 `Read`”新测试的改前 / 改后复核。
- `RCC.md` 默认注入（`0.3.3`）：[46 RCC.md 默认注入复核](docs/review/46-rcc-md-default.md) — 自动加载与 `RCC_NO_RCC=1` 关闭、/doctor 来源与大小、解除与 `--allow-edit` 互斥、链接/重解析点/大小/UTF-8 拒绝、日志不外泄与语义变更记录的改前 / 改后复核。
- Skills 模型可发现（`0.3.4`）：[47 Skills 模型可发现复核](docs/review/47-skills-discoverable.md) — 系统提示索引（未信任目录不出现）、`Skill` 工具按调用展开正文、结果与索引预算、`/skills` 不变、编辑/Shell 关闭与子代理不开放的改前 / 改后复核。
- 搜索并行化（`0.3.5`）：[48 搜索并行化复核](docs/review/48-search-parallel.md) — `WalkBuilder::build_parallel()` + 自定义过滤/`.gitignore` 规则缓存、深度/预算/原子计数、排序与取消 `WalkState::Quit`、三组 corpus 直调扫描 4.13–4.55×、五条 CLI 命令与 `0.3.4` 逐字节一致的改前 / 改后复核。
- 级联压缩（`0.3.6`）：[49 级联压缩复核](docs/review/49-cascade-compaction.md) — 三级级联边界、`/compact model` 无工具摘要与失败回退、`Objective` 完整 Q 时省略、OpenAI/Anthropic 回环、摘要用量待记与 `accept_real.py` R9（凭据不入库，未实跑）的改前 / 改后复核。
- 摘要增量合并（`0.3.7`）：[50 模型摘要增量合并复核](docs/review/50-model-summary-merge.md) — 已有摘要的增量合并 prompt、无新 pair 不调用、合并失败保留旧摘要、`Provider::summarize(prompt)` 收窄、OpenAI 回环与 `accept_real.py` R10（凭据不入库，未实跑）的改前 / 改后复核。
- 摘要刷新与可见性（`0.3.8`）：[51 模型摘要刷新复核](docs/review/51-model-summary-refresh.md) — `/compact model refresh` 显式绕过已覆盖分支、失败保留旧摘要/首次失败回退本地模板、`/context` 摘要覆盖字段与默认输出兼容、`Selection.model`/`Stats.summary`、OpenAI 回环与 `accept_real.py` R11（凭据不入库，未实跑）的改前 / 改后复核。
- 检查点原子发布（`0.3.9`）：[52 状态目录检查点原子发布复核](docs/review/52-state-checkpoint-durability.md) — staging 名 + `persist_noclobber` 发布、提交锁内清理 `.rcc-stage-*`、强杀后锁释放、只读目标拒绝与既有检查点兼容的改前 / 改后复核。
- 会话导出（`0.3.10`）：[53 会话导出复核](docs/review/53-session-export.md) — `/export PATH` 固定 Markdown、`create_new` 防覆盖/链接、空路径/缺失父目录错误、`--no-save` 导出与既有存储测试回归的改前 / 改后复核。
- 会话清理（`0.3.11`）：[54 会话清理复核](docs/review/54-session-prune.md) — `/sessions prune KEEP` 最近优先保留与当前会话保护、忙碌会话 `try_lock` 跳过与释放重试、参数范围校验、不删 `.lock`/检查点/其它目录的改前 / 改后复核。
- MCP stderr 采集（`0.3.12`）：[55 MCP stdio stderr 有界采集复核](docs/review/55-mcp-stderr-capture.md) — 子进程 stderr 后台 drain 保留 2 KiB 尾部、仅协议/调用失败输出净化后的 ≤512 字符 `MCP stderr:`、成功路径不转发、超长截断与 `noisy` 正常输出验证的改前 / 改后复核。
- 会话清理 CLI（`0.3.13`）：[56 命令行 `sessions prune` 复核](docs/review/56-sessions-prune-cli.md) — 非交互 `rcc sessions prune KEEP` 参数校验、3 会话保留最新、非法参数退出码 2 且不删除、复用 `session::prune` 的改前 / 改后复核。
- 用户规则禁用开关（`0.3.14`）：[57 用户规则禁用开关复核](docs/review/57-user-rules-disable.md) — `RCC_NO_USER_RULES=1` 跳过用户规则且不校验、非法 JSON 被跳过、非法值退出码 2 且零请求、既有规则测试回归的改前 / 改后复核。
- 结果审计（`0.3.15`）：[58 工具审批/执行结果审计复核](docs/review/58-permission-result-audit.md) — 预检记录加 `phase`、结果记录按 Outcome 写 status（ok/denied/declined/failed 等）、结果写失败仅告警、4 条记录字段断言与既有审计闭合回归的改前 / 改后复核。
- 导出流式写出（`0.3.16`）：[59 `/export` 流式写出复核](docs/review/59-export-streaming.md) — `BufWriter` 分段写 Markdown、输出字节/错误清理/拒绝覆盖不变、既有导出测试回归的改前 / 改后复核。
- 规则命中来源审计（`0.3.17`）：[60 规则命中来源审计复核](docs/review/60-rule-source-audit.md) — `RuleSource` 来源标签、`explain_call` 返回命中规则、预检审计新增 `rule_source`/`rule_match`、决策行为与结果审计不变的改前 / 改后复核。
- 清理 dry-run（`0.3.18`）：[61 `sessions prune --dry-run` 复核](docs/review/61-sessions-prune-dry-run.md) — `prune_dry_run` 与真实清理共用 `prune_mode`、忙碌跳过同口径、只报告计数不删文件、CLI 参数校验与既有 prune 行为回归的改前 / 改后复核。
- 交互清理 dry-run（`0.3.19`）：[62 交互 `/sessions prune --dry-run` 复核](docs/review/62-interactive-prune-dry-run.md) — 复用 `prune_dry_run` 与当前会话保护、Usage 保留旧前缀、dry-run 不删文件与默认真实删除回归的改前 / 改后复核。
- 审计轮转/锁（`0.3.20`）：[63 审计文件跨进程锁与按大小轮转复核](docs/review/63-audit-rotation.md) — `<FILE>.lock` 独占追加与轮转、`RCC_AUDIT_ROTATE_BYTES` 校验、单备份 `.1`、非法值联网前退出 2 与既有审计闭合回归的改前 / 改后复核。
- 审批方式细分（`0.3.21`）：[64 审计结果记录审批方式细分复核](docs/review/64-approval-audit.md) — precheck 结果区分 `auto`/`confirm`/`none`、队列 FIFO 消费、结果记录新增 `approval`、既有 status/写失败语义不变与 Shell ask 拒绝确认路径测试的改前 / 改后复核。
- MCP stderr 前尾保留（`0.3.22`）：[65 MCP stderr 前尾保留复核](docs/review/65-mcp-stderr-head-tail.md) — 捕获改为前 1 KiB + 后 1 KiB、输出 256 + `...` + 253（≤512）、触发条件不变与超长 stderr 前后 marker 断言回归的改前 / 改后复核。
- MCP stderr 超时/取消诊断（`0.3.23`）：[66 MCP stderr 超时/取消诊断复核](docs/review/66-mcp-stderr-timeout.md) — list/perform 扩展 `Timeout`/`Cancelled`、call 扩展 `Timeout`/`Cancelled`、有界摘要与错误语义不变、超时 noisy 测试的改前 / 改后复核。
- Hook payload 截断标记（`0.3.24`）：[67 Hook payload 截断标记复核](docs/review/67-hooks-truncation-marker.md) — `clamp` 超限时追加 `…[truncated]`、env 1024 与 stdin 3800 共用、未超限不加标记与既有 hooks 测试回归的改前 / 改后复核。
- Read deny 过滤搜索（`0.3.25`）：[68 Read deny 自动过滤 Glob/Grep 复核](docs/review/68-read-deny-filter-search.md) — `Read` Deny 自动隐藏 Glob/Grep 候选、`Read` Allow 不充当搜索白名单、路径过滤测试与既有规则回归的改前 / 改后复核。
- GitHub Actions 跨平台验证（`0.3.26`）：[69 GitHub Actions 跨平台验证基座复核](docs/review/69-github-actions-matrix.md) — workflow 矩阵、首次 11 个 Unix `flush of closed file` 测试错误、`close_stdin` 修复、Ubuntu/macOS run 成功与 Linux coverage 92.55% 的改前 / 改后复核。
- REL-01 真实模型验收重跑（`0.3.27`）：[70 REL-01 真实模型验收重跑复核](docs/review/70-real-acceptance-rerun.md) — 第三方中转（One-API 兼容）端点凭据全量 R1–R11 `11/11 passed`（含首次实跑 R9/R10/R11）、本地 339 测试与 92.55% 覆盖不变的改前 / 改后复核。
- Shell 沙箱第一批（`0.3.28`）：[71 Shell 沙箱第一批复核](docs/review/71-shell-sandbox.md) — `--sandbox` Windows Job Object 内存/进程/清理与 Linux Landlock 写隔离、macOS 拒绝、345 测试与 92.44% 覆盖的改前 / 改后复核。
- Shell 沙箱第二批（`0.3.29`）：[72 Shell 沙箱第二批复核](docs/review/72-low-integrity-sandbox.md) — Windows Low 完整性写隔离（受限 Low 令牌 + `CreateProcessAsUserW`、root 标签降 / 还原、`TEMP` 重定向）、实现期修出的 verbatim 工作目录 / 规范 SID / 属性列表问题、353 测试与 92.48% 覆盖的改前 / 改后复核。
- Linux 沙箱临时目录（`0.3.30`）：[73 Shell 沙箱第三批复核](docs/review/73-linux-sandbox-tmpdir.md) — 平台无关的 `Guard`、`TMPDIR` 重定向、本机 Linux 容器实测与未实测项、354 测试与 92.50% 覆盖的改前 / 改后复核。
- 文档轮 2（`0.3.30`）：[74 README 中英文提升复核](docs/review/74-readme-round.md) — 15 项改前发现（过时数字、缺失功能、失效锚点、导航与架构图、英文入口的已知边界）的修正记录，以及「macOS job 因 runner 容量被取消、不是测试失败」的判读。
- Windows 输出代码页解码（`0.3.31`）：[75 Windows Shell 输出代码页解码复核](docs/review/75-windows-output-codepage.md) — UTF-8 快路径 + 控制台输出代码页 → OEM → ANSI 严格回退、GBK 字节端到端解出 `拒绝访问`、实现期只修出版本号与 `--locked` 的顺序问题。
- 会话清理回收侧车（`0.3.32`）：[76 会话清理回收 `.lock` 侧车复核](docs/review/76-prune-lock-reclaim.md) — 删会话连带删侧车、真实清理回收无主侧车（`try_lock` 跳过忙碌）、`--dry-run` 与查询路径不动文件的改前 / 改后复核。
- 审计失败原因（`0.3.33`）：[77 结果审计记录失败原因复核](docs/review/77-audit-failure-message.md) — 仅 `status=failed` 附 `message`（截 256 字符 + `…`）、300 汉字截断与未知技能端到端断言。
- 三轮集中审查（`0.3.31`–`0.3.33`）：[78 三轮批次集中审查](docs/review/78-batch-review.md) — `verify.py` + `coverage.py` 完整验证（360 项测试、92.58% 行覆盖）、按文件行号的 16 条问题（2 阻断已修 / 4 中 / 10 低）与后续四轮的具体做法。
- 文档质量评估（`0.3.30` 快照）：[79 文档质量评估](docs/review/79-doc-quality-review.md) — 只读评估中英文 README 与 `docs/` 的加权评分（中文 B+ / 英文 C+）、C1–C14 与 E1–E18 问题清单、`docs/19-source-guide.md` 过期证据；P0/P1 结论已由 `0.3.34` 文档轮落地。
- 代码页回退策略定稿（`0.3.37`）：[80 代码页回退策略定稿复核](docs/review/80-code-page-fallback-policy.md) — 修前失败样本（截断的 UTF-8 整段乱码、截断的 GBK 整段丢失、单字节代码页对 GBK 字节"成功"）、为何不采用"只保留多字节代码页"、Rust 131 单测 + 11 集成与 Python 232、覆盖率 92.75%；非 936 系统未实测
- 测试套件不再开控制台窗口（`0.3.37`）：[81 测试套件不再开控制台窗口复核](docs/review/81-test-suite-console-window.md) — 5 个取消用例每轮弹 5 个窗口的来源、无窗口的私有控制台、标准流显式传递（实现期发现输出丢失）、会启动进程的 9 个脚本经共用模块在无控制台宿主下不再开窗，实测全程窗口数 0
- 测试可维护性（`0.3.37`）：[82 测试可维护性复核](docs/review/82-test-maintainability.md) — 侧车回收断言拆成独立用例（D3），两个隔离单测改为带子进程输出的断言（D4）；[审查 78](docs/review/78-batch-review.md) 第四节的四轮至此全部落地
- MCP stdio 响应读取上限（`0.3.38`）：[83 MCP stdio 响应读取上限复核](docs/review/83-mcp-stdout-bound.md) — 修前 6 MiB 回复被整包接受；4 MiB 上限加在启动服务器的函数上覆盖三处调用点；Rust 132 单测 + 11 集成、Python 233、覆盖率 92.78%
- 检查点目录同步（`0.3.39`）：[84 Windows 检查点目录同步复核](docs/review/84-windows-checkpoint-dir-sync.md) — 修前 Windows 下检查点目录项从未刷新；本机 NTFS 探测确认目录句柄刷新被接受；std `custom_flags` 实现不加 FFI；Rust 133 单测 + 11 集成、Python 233、覆盖率 92.80%；真实掉电未实测
- 检查点发布失败闭合（`0.3.40`）：[85 检查点发布失败闭合复核](docs/review/85-checkpoint-publish-fail-closed.md) — 修前 `sync_dir` 失败仍返回成功 id；`publish` 失败闭合、两条失败统一 `Checkpoint unavailable`；句柄守卫挡改名（err 32）、`icacls` deny 挡重开（err 5）；Rust 135 单测 + 11 集成、Python 234、覆盖率 92.81%；真实掉电未实测
- 取消竞态专测（`0.3.41`）：[86 取消竞态专测复核](docs/review/86-cancel-race-tests.md) — 探针证实 tokio 信号锁存；三专测钉死 Edit 提交不可抢占、非 TTY 审批取消、只读批次取消的退出码与副作用边界；产品源码零改动
- 第三方许可全文收录（`0.3.42`）：[87 第三方许可全文收录复核](docs/review/87-third-party-license-texts.md) — 修前汇总「缺失 3」；`licenses/` 旁车收录 3 个 crate 的 7 份文本并 SHA-256 锚定；脚本失败闭合校验旁车、新增 `--check`；196 crate 正文全覆盖、113 正文块
- 项目规则自动发现（`0.3.43`）：[88 项目规则自动发现复核](docs/review/88-project-rules-auto-discovery.md) — 修前 `--root` 运行不读 `DIR/.rcc/rules.json`；deny-only 自动发现、显式信任接管、`RCC_NO_PROJECT_RULES` 开关失败闭合；code review 修正 `chat` 入口在 `--trust-rules` 下仍跑自动发现导致 allow 规则启动失败并补 e2e；Rust 138 单测 + 11 集成、Python 239、覆盖率 92.97%；`doctor` 与直跑路径未接入
- 文档轮 3（`0.3.43`）：[89 文档轮 3 复核](docs/review/89-readme-round-3.md) — 修正 14 项过时数字、残缺语句与 CR-008 遗留表述（含「取消有边界」「隐式项目发现」两行重写、`Skill` 子代理说明、文档导航 01–89）；英文 Known boundaries 补齐权限规则 v1 与取消边界两条；链接 180 文件 1369 条 0 断链
- 全量命中规则枚举（`0.3.44`）：[90 全量命中规则枚举复核](docs/review/90-rule-hit-enumeration.md) — 修前预检只记最高优先级一条规则；新增附加字段 `rule_matches`（按 user → cli → project 加载顺序列出全部命中，无命中 `[]`，base Deny 与 repeated_denial 仍列语法命中，Glob/Grep 调用级空数组，result 记录不含该字段），`rule_source`/`rule_match` 不变；Rust 139 单测 + 11 集成、Python 240、覆盖率 93.01%
- 审计日志多代轮转（`0.3.45`）：[91 审计日志多代轮转复核](docs/review/91-audit-multi-generation-rotation.md) — 修前只保留 `FILE.1` 单备份；新增 `RCC_AUDIT_ROTATE_GENERATIONS=1..=16`（缺省 1），轮转前预校验全部备份槽（链接/目录拒绝且不改文件），删除 `.N` 后逆序改名；非法值 `0/17/x` 联网前退出 2；Rust 140 单测 + 11 集成、Python 241、覆盖率 93.03%
- 会话按龄清理（`0.3.46`）：[92 会话按龄清理复核](docs/review/92-session-prune-older-than.md) — 修前 `sessions prune` 与交互 `/sessions prune` 只按 KEEP 清理；新增 `--older-than DAYS`（1..=36500，KEEP 后与 `--dry-run` 任意顺序），只删最后一条记录 `at < now - DAYS × 86_400_000` 的候选，仍保留最新 KEEP 与当前会话、忙碌跳过；非法值清理前退出 2，不引入自动过期；Rust 141 单测 + 11 集成、Python 242、覆盖率 93.15%
- Subagent 规则审批（`0.3.47`）：[93 Subagent 规则 ask 审批复核](docs/review/93-subagent-ask-rules.md) — 修前 `Subagent` 写 `ask` 在规则加载时被拒（exit 2）；`ask` 现支持 `Subagent`，命中时启动前打印有界转义 prompt 预览（512 字符 + 原字节数）并复用六位确认，默认 `--allow-subagent` 仍是静默 `Allow`；批准后走只读子代理，拒绝返回 `Declined` 且零子请求，子代理仍不可递归；`Read`/`Glob`/`Grep`/`Skill` 仍拒绝 `ask`；Rust 142 单测 + 11 集成、Python 243、覆盖率 93.08%
- F2 粘贴超限回滚（`0.3.48`）：[94 F2 粘贴超限整笔回滚复核](docs/review/94-f2-paste-overflow.md) — 修前 F2 内逐键插入超限后保留 65534 字节前缀；进入 F2 快照草稿、超限恢复并忽略后续插入，非 F2 括号粘贴不变；Rust 144 单测 + 11 集成、Python 243、覆盖率 93.11%
- MCP 握手/列表阶段 ESC 取消（`0.3.49`）：[95 MCP 握手与列表阶段 ESC 取消复核](docs/review/95-mcp-handshake-esc.md) — 修前握手/列表只监听 Ctrl+C 与 timeout，增强终端 ESC 只能等超时；增强终端 `Bridge::call` 中初始化握手与分页 `tools/list` 响应 ESC（`request_cancelable` 取消优先），`Cancelled` 经 `Bridge` 置 stop 并以 130 退出、沿用 200 ms 后结束子进程树；CLI/启动发现/非 TTY 保持非交互，`call_tool` 与 close 不变，握手/列表取消不发送 `notifications/cancelled`；Rust 145 单测 + 11 集成、Python 243、覆盖率 93.12%
- 会话另存快照与按路径恢复（`0.3.50`）：[96 会话另存快照与按路径恢复复核](docs/review/96-session-save-as.md) — 修前 `/save` 只重试原日志、会话只能按当前目录 ID 恢复；新增 `/save PATH` 原子新建快照与 `--resume PATH`/`/resume PATH` 按路径恢复，侧车锁、cwd 校验、快照不被 prune；Rust 146 单测 + 11 集成、Python 248、覆盖率 93.21%
- 共享 hook 总预算（`0.3.51`）：[97 同一问题内共享 hook 总预算复核](docs/review/97-shared-hook-budget.md) — 修前每条 Pre/Post/Stop 链各自新建绝对 deadline；`Hooks` 持有共享 `ChainBudget`（`Arc<Mutex<Duration>>`），同一问题内跨全部 hook 事件与同批多调用共享、只扣 hook 实际运行时长；Pre/Stop fail-closed 与 Post 单条告警不变，缺省仍不限；Rust 148 单测 + 11 集成、Python 250、覆盖率 93.19%
- 子代理可选 description 标签（`0.3.52`）：[98 子代理可选 description 标签复核](docs/review/98-subagent-description.md) — 修前 `SubagentArgs` 仅有 `prompt` 且 `deny_unknown_fields`，带 `description` 的调用解析失败、schema 与 Ask 预览也没有标签；新增可选 `description`（trim 后非空、≤120 Unicode 字符、无控制字符），仅接入 schema、`wire_args` 与 Ask 预览；权限规则、拒绝计数、Hook 输入、审批 token 与子代理 prompt 仍只认 `prompt`；Rust 149 单测 + 11 集成、Python 250、覆盖率 93.25%
- Shell 合并输出总量上限（`0.3.53`）：[99 Shell 合并输出总量上限复核](docs/review/99-shell-output-cap.md) — 修前每流 32 KiB 截断后仍读到 EOF，无合并总量上限，洪泛命令只能等到超时；新增共享 `OutputBudget`（4 MiB 合并上限，超限终止进程树并失败，快速退出 join 后复检，取消优先）；3 个单测 + 3 个 e2e；Rust 152 单测 + 11 集成、Python 253、覆盖率 93.31%
- 拒绝结果原因入审计（`0.3.54`）：[100 拒绝结果原因入审计复核](docs/review/100-result-denial-reason.md) — 修前 `denied` 结果只有 `status`/`approval`；结果审计对 `denied` 增加封闭 `reason`（`base_deny`/`rule_deny`/`repeated_denial`/`audit_failed`/`read_unavailable`/`execution_deny`），预检与其他状态不变、`denied` 仍无 `message`；Rust 154 单测 + 11 集成、Python 254、覆盖率 93.42%
- 同一问题内 allow-always 审批记忆（`0.3.55`）：[101 同一问题内 allow-always 审批记忆复核](docs/review/101-allow-always-approval.md) — 修前只支持当次六位确认，无问题内记忆；确认码加 `!` 在当前问题内记住精确调用（工具 + 完整参数，排除调用 ID），首次 Always 审计 `confirm`、后续 `remembered`，当次 `Once` 不记忆；预览始终显示，Deny/CLI 下限/连续拒绝/审计写失败不被绕过；Rust 157 单测 + 11 集成、Python 255、覆盖率 93.46%
- PreToolUse 改写链输入衔接（`0.3.56`）：[102 PreToolUse 改写链输入衔接复核](docs/review/102-chained-hook-input.md) — 修前后续 hook 仍看到原始 `a.txt` 并按旧规则阻断，多改写 last-wins 且中间非法要等全部 hook 跑完才失败；新增 `pre_tool_use_chained` 与 `main` 的 `normalize` 回调，逐步按原工具 `tools::parse` 并映射为 `hook_input` 后更新 `current`，中间非法立即失败闭合、后续 hook 不运行、沿用整批阻断文案；末尾 `effective` 重解析保留；旧原始入口仅 `#[cfg(test)]`；Rust 158 单测 + 11 集成、Python 256、覆盖率 93.46%
- 子代理继承 RCC.md 项目偏好（`0.3.57`）：[103 子代理继承 RCC.md 项目偏好复核](docs/review/103-subagent-project-preferences.md) — 修前 `readonly_child` 硬编码 `instructions: None`，父请求带 `Project preferences from RCC.md` 而子请求只有 `prompt`；子注册表改为复制父已加载的 `instructions`，子请求开头带同一份偏好消息，父未加载或 `RCC_NO_RCC=1` 时仍只有 `prompt`；不重新读盘、不注入技能索引、不扩权限；新增 1 单测 + 1 e2e，Rust 159 单测 + 11 集成、Python 257、覆盖率 93.47%
- Mcp 规则按参数约束（`0.3.58`）：[104 Mcp 规则按参数约束复核](docs/review/104-mcp-argument-rules.md) — 修前 `Mcp` 规则只匹配工具名，`allow` 等于自动批准所有参数；本批 `Mcp` 规则可带可选 `arguments`（参数名 → glob，仅 `Mcp`、1..8 个、字符串值），工具名与全部参数约束同时命中才参与 Deny > Ask > Allow 合并；审计仍不记参数；新增 1 单测 + 1 e2e（另 4 条非法规则 e2e 断言），Rust 160 单测 + 11 集成、Python 258、覆盖率 93.53%
- Shell 可选 stdin（`0.3.59`）：[105 Shell 可选 stdin 复核](docs/review/105-shell-stdin.md) — 修前 Shell 子进程 stdin 固定为 null，模型只能把数据拼进命令行（经 shell 引号/转义解析）或落临时文件；本批 `Shell` 新增可选 `stdin`（≤16384 字节、无 NUL）经管道一次性写入，预览新增 `stdin <shown>` 行（转义、512 字符截断并附字节数），`--sandbox` 下所有平台在预览前拒绝；`allow-always` 记忆键含 `stdin`，hook_input/规则/审计仍只看 `command`；新增 1 单测 + 2 e2e，Rust 161 单测 + 11 集成、Python 260、覆盖率 93.60%；Windows `sort` 对 LF 管道输入输出 `???`（纯 Python 复现）的改前 / 改后复核。
- UserPromptSubmit hook（`0.3.61`）：[107 UserPromptSubmit hook 复核](docs/review/107-user-prompt-submit-hook.md) — 修前 prompts 无项目级入口，本批新增第四个 hook 事件：模型请求前按严格 JSON 协议放行/拒绝，block/错误/超时/非法输出 fail-closed 且不发起请求；`-p` 退出码 2、chat 提示后继续；stdin/env 载荷 `{"event":"UserPromptSubmit","prompt":"..."}`；164 单测 + 11 集成 + 265 Python = 440、覆盖率 11824/12633 = 93.60%。
- Read 规则的 ask 审批（`0.3.60`）：[106 Read 规则的 ask 审批复核](docs/review/106-read-ask-rules.md) — 修前 `Read` 写 `ask` 在加载规则时即被拒绝（`Ask is only supported for Edit, Write, Shell, Mcp and Subagent rules`，联网前退出码 2）；本批把 `ask` 扩到 `Read`：命中时读取前打印 `READ <path>` 并六位确认，`!` 记忆同样适用，拒绝返回 `Declined` 且不读；`Ask` 调用的 precheck 延后到确认循环内，审计 `approval` 如实记 `remembered`；`Glob`/`Grep`/`Skill` 仍拒绝；163 单测 + 11 集成 + 262 Python = 436、覆盖率 11719/12519 = 93.61%。

---

## 路线图

- **0.3.61（当前）**: HOOK-02（第四个 hooks 事件 `UserPromptSubmit`，见 [102](docs/102-user-prompt-submit-hook.md)）：模型请求前运行，沿用严格 JSON 决策协议（空/`allow` 放行，`block`/非零退出/超时/截断/非法 JSON fail-closed），拒绝时不发起模型请求也不保存本轮；`-p` 打印 `Hook blocked: <reason>` 退出 2，`chat` 打印后继续；只放行/拒绝，不改写/不附加上下文；stdin/env 载荷 `{"event":"UserPromptSubmit","prompt":"..."}`，计入共享 `total_timeout_ms` 预算；见 [107](docs/review/107-user-prompt-submit-hook.md)
- **0.3.60**: PERM-03（Read 规则的 ask 审批，见 [101](docs/101-read-ask-rules.md)）：规则把 `Read` 判为 `Ask` 时在读取前打印 `READ <path>` 并六位确认，`!` 记入本问题内精确调用记忆（之后仍打印 `READ` 行但不再询问），拒绝返回 `Declined` 且不读，Esc 取消本组其余调用；`Ask` 调用的 precheck 延后到确认循环内，审计 `approval` 反映 `remembered`；`Glob`/`Grep`/`Skill` 仍拒绝 `ask`，Deny > Ask > Allow 与 CLI 硬下限不变。
- **0.3.59**: SH-01（Shell 可选 stdin，见 [100](docs/100-shell-stdin.md)）：`Shell` 新增可选 `stdin` 文本（≤16384 字节、无 NUL，省略或 `null` 等价于 stdin 关闭），经 `shell::run_with_env_input` 的管道写线程一次性写入子进程；预览在 `$ <command>` 后新增 `stdin <shown>` 行；`--sandbox` 下所有平台在打印预览前拒绝（`Shell stdin is not supported under the sandbox`）；hook_input、规则 target、连续拒绝计数、审批标签仍只看 command，allow-always 记忆键含 stdin；输出上限/截断/超时/取消口径不变；见 [105](docs/review/105-shell-stdin.md)
- **0.3.58**: PERM-03（Mcp 规则按参数约束，见 [99](docs/99-mcp-argument-rules.md)）：`Mcp` 规则可带可选 `arguments`（参数名 → glob，1..8 个，名称 1..64 字节、glob 1..512 字节、可编译、无 NUL，值必须是字符串），字符串原样、数字/布尔按 JSON 文本匹配，`null`/数组/对象永不匹配，全部列出参数命中且工具名命中才算规则命中，未列出参数忽略；优先级 Deny > Ask > Allow、审批预览、连续拒绝计数与审计口径不变，隐式项目 deny 规则同样可用；见 [104](docs/review/104-mcp-argument-rules.md)
- **0.3.57**: SUBAGENT-01（子代理继承 RCC.md 项目偏好，见 [98](docs/98-subagent-project-preferences.md)）：`Registry::readonly_child` 把父注册表已加载的 `instructions`（`--root` 自动发现或 `--trust-rcc` 指定的 `RCC.md`）复制进子注册表，子代理内层 `try_run` 经 `context::fit` 生成与父相同的 `Project preferences from RCC.md` 用户消息，再接子 `prompt`；父未加载或 `RCC_NO_RCC=1` 时子请求仍只有 `prompt`；不重新读取磁盘、不注入技能索引、不暴露 `Skill`/写/Shell/递归，审批、审计、预算与 `/usage` 口径不变；见 [103](docs/review/103-subagent-project-preferences.md)
- **0.3.56**: HOOK-02（PreToolUse 改写链的输入衔接，见 [97](docs/97-chained-hook-input.md)）：多个匹配 `PreToolUse` hook 依次执行，每个 hook 的 stdin/环境变量事件输入基于此前改写后的规范化 `hook_input`；每一步 `updated_input` 先按原工具用 `tools::parse` 与 `hook_input` 校验规范化，成功后才更新当前输入并保留为最后有效改写；中间非法立即失败闭合，后续 hook 不再运行，沿用 `Hook blocked: invalid updated_input` 与 `batch skipped` 文案且不进入权限/审计/审批/执行；仍仅同工具改写，模型历史原参数、`PostToolUse`/`Stop` 忽略改写、`block` 优先、预算/超时/输出上限不变；末尾 `effective` 重解析保留；无新参数/依赖
- **0.3.55**: PERM-03（同一问题内 allow-always 审批记忆，见 [96](docs/96-allow-always-approval.md)）：交互确认接受六位确认码（当次 `Once`）或确认码加 `!`（当前问题内 `Always`，只记住同工具同完整参数的调用），首次 `Always` 仍显示预览并审计 `confirm`，后续命中记 `remembered` 且跳过询问但仍显示预览；当次 `Once` 不记忆，新问题/新进程/只读子代理重置，不写规则文件、不跨会话持久化；`Deny`、CLI 下限、连续拒绝与审计写失败不被绕过；无新参数/依赖
- **0.3.54**: PERM-03（拒绝结果原因入审计，见 [95](docs/95-result-denial-reason.md)）：结果审计仅对 `status=denied` 增加封闭 `reason`（`base_deny` / `rule_deny` / `repeated_denial` / `audit_failed` / `read_unavailable` / `execution_deny`），策略原因由 `explain_call` 判定，预检与其他状态不变、`denied` 仍不写 `message`，状态/审批/拒绝计数不变；无新参数/依赖
- **0.3.53**: SH-01（Shell 合并输出总量上限，见 [94](docs/94-shell-output-cap.md)）：一次 Shell/hook 命令的 stdout 与 stderr 共享 4 MiB 合并读取上限；超过即终止进程树并失败（Shell 返回 `Shell output exceeded 4 MiB; process tree terminated`，hook 返回 `hook output exceeded 4 MiB`），恰好 4 MiB 成功，上限以内仍按每流 32 KiB 保留并截断；取消优先于预算，快速退出在 join 后复检；无新参数/依赖
- **0.3.52**: SUBAGENT-01（子代理可选 description 标签，见 [93](docs/93-subagent-description.md)）：`Subagent` 增加可选 `description`（trim 后非空、≤120 Unicode 字符、无控制字符），schema 声明 `maxLength: 120` 且 `required` 仍只有 `prompt`；`wire_args` 仅在提供时输出；Ask 审批预览在 `SUBAGENT` 后打印 `description <转义标签>` 再接原有有界 prompt 预览与 `subagent:{prompt}` 确认标签；`Allow` 路径不显示，标签不进入权限匹配、拒绝计数、Hook 输入或子代理上下文
- **0.3.51**: HOOK-02（同一问题内共享 hook 总预算，见 [92](docs/92-shared-hook-budget.md)）：`total_timeout_ms` 从每链独立改为同一问题内全部 Pre/Post/Stop 事件与同批多调用共享；`Hooks` 持有 `ChainBudget`（`Arc<Mutex<Duration>>`），`run_entry` 只按 hook 实际运行时长扣减（模型/工具/事件间空闲不计入）；Pre/Stop fail-closed 与 Post 单条告警不变，未设置仍不限，校验仍为 100..=300000；每次提问重新加载并重置预算
- **0.3.50**: STORE-02（会话另存快照与按路径恢复，见 [91](docs/91-session-save-as.md)）：`/save PATH` 在同父目录以临时文件 + `sync_all` + `persist_noclobber` 原子新建 JSONL 快照（拒绝覆盖、空会话与 `--no-save`，不建父目录）；`--resume PATH`/`/resume PATH` 恢复任意快照（校验 16 位 id、`version=1` 与 `meta.cwd`，侧车锁 `<PATH>.lock`），`Log.path` 使恢复后追加写回快照而原日志不变；快照不进 `/sessions`、不被 `prune` 清理
- **0.3.49**: MCP-02（MCP 握手与列表阶段 ESC 取消，见 [90](docs/90-mcp-handshake-esc.md)）：`request` 新增 `interactive` 开关并抽出 `request_cancelable`（取消 → Ctrl+C → timeout）；仅增强终端 `Bridge::call` 在 `Raw::enter` 后让 `call_stdio` 的初始化握手与分页 `tools/list` 响应 ESC，取消经 `CallFailure::Cancelled` 置 stop 并以 130 退出；握手/列表取消不发送 `notifications/cancelled`，CLI/启动发现/非 TTY 保持 false
- **0.3.48**: TERM-01（F2 粘贴超限整笔回滚，见 [89](docs/89-f2-paste-overflow.md)）：修复 F2 逐键粘贴超限后保留前缀；进入 F2 时快照草稿，超限整笔恢复并忽略后续输入直到 Enter；非 F2 括号粘贴不变
- **0.3.47**: PERM-03（Subagent 规则 `ask` 审批，见 [88](docs/88-subagent-ask-rules.md)）：`Subagent` 规则可用 `ask`；决策 `Ask` 时在子代理启动前打印有界转义 prompt 预览（最多 512 字符 + 原字节数）并复用六位确认；批准后才启动只读子代理，拒绝返回 `Declined` 且零子请求，默认 `--allow-subagent` 的 `Allow` 不询问；`Read`/`Glob`/`Grep`/`Skill` 仍拒绝 `ask`
- **0.3.46**: STORE-02（会话按龄手动清理，见 [87](docs/87-session-prune-older-than.md)）：CLI 与交互 `prune KEEP [--dry-run] [--older-than DAYS]`（DAYS 1..=36500，KEEP 后任意顺序）；只删最后一条记录 `at < now - DAYS×86_400_000` 的候选，仍保留最新 KEEP 个与当前会话、忙碌跳过；`--dry-run` 只计数，非法参数清理前拒绝（CLI 退出码 2）；不引入自动过期或压缩归档
- **0.3.45**: PERM-03（审计日志多代轮转，见 [86](docs/86-audit-multi-generation-rotation.md)）：`RCC_AUDIT_ROTATE_GENERATIONS=1..=16`（缺省 1 保持单备份）控制 `--rules-audit FILE` 备份代数，轮转前预校验 `FILE.1..FILE.N` 全部槽位（链接/非普通文件拒绝且不改动任何文件），删除 `.N` 后逆序改名保留 N 代；非法值 `0/17/x` 联网前退出 2；不做压缩
- **0.3.44**: PERM-03（权限规则全量命中枚举，见 [85](docs/85-rule-hit-enumeration.md)）：预检审计新增附加字段 `rule_matches`，按 user → cli → project 加载顺序列出本次调用匹配的全部目标规则（`source`/`decision`/`match`），`rule_source`/`rule_match` 仍只记最高优先级胜出者；无命中为 `[]`，base Deny 与 `repeated_denial` 仍列语法命中，`Glob`/`Grep` 调用级为空数组，`phase=result` 不含该字段
- **0.3.43**: PERM-03（项目规则 deny-only 自动发现，见 [84](docs/84-project-rules-auto-discovery.md)）：`--root` 自动发现 `DIR/.rcc/rules.json`——缺失视为无规则，仅接受 deny 规则（allow/ask 启动即拒、须显式 `--trust-rules`），`RCC_NO_PROJECT_RULES=1` 跳过发现、其它值联网前失败闭合；`chat` 入口在 `--trust-rules` 下跳过自动发现（code review 修正）；命中来源审计为 `project`
- **0.3.42**: REL-02 第一批（第三方许可全文收录，见 [83](docs/83-third-party-license-texts.md)）：registry 缺失许可文件的 3 个 crate（r-efi 7.2.0、winapi-i686/x86_64-pc-windows-gnu 0.4.0）以 `licenses/` 旁车收录 7 份许可正文并在 `manifest.json` 锚定 SHA-256；`scripts/third_party.py` 失败闭合校验旁车并新增 `--check`；`THIRD-PARTY.md` 达到 196/196 全覆盖（缺失 3→0、正文块 111→113）
- **0.3.41**: CR-008 收口（取消竞态专测，见 [82](docs/82-cancel-race-tests.md)）：探针证实 tokio 信号锁存——审批阻塞读 / Edit 提交等同步段期间到达的 Ctrl+C 在下一个 await 交付；三专测钉死 Edit 提交段不可抢占（文件完整替换 + 检查点留存 + exit 130）、非 TTY 审批取消（文件不变 + 无检查点）、只读批次执行中取消（请求数 1）；产品源码零改动
- **0.3.40**: FS-01 第三批（检查点发布失败闭合，见 [81](docs/81-checkpoint-publish-fail-closed.md)）：`Plan::save` 发布段抽成 `publish`——`persist_noclobber` 失败或目录同步失败（删除刚发布的检查点）统一返回 `Checkpoint unavailable`，不再返回目录项未落盘的成功 id；单测以 `icacls`/`chmod` 守卫覆盖 `sync_dir` 失败分支，e2e 以 share=0 目录句柄守卫锁定 `persist_noclobber` 失败分支与释放后重试成功
- **0.3.39**: FS-01 第二批（Windows 检查点目录同步，见 [80](docs/80-windows-checkpoint-dir-sync.md)）：Windows 下以 `FILE_FLAG_BACKUP_SEMANTICS` 打开检查点目录句柄并 `sync_all`（映射 `FlushFileBuffers`），发布检查点后目录项与数据本体落在同一持久性层级；`sync_dir` 返回是否成功，`Plan::save` 调用语义不变
- **0.3.38**: MCP-02 第四批（stdio 响应读取上限，见 [79](docs/79-mcp-stdout-bound.md)）：每个 stdio 服务器进程一次运行最多读入 4 MiB 标准输出，超出即按协议错误拒绝并结束子进程；此前"结果截到 16 KiB"发生在整条回复读入之后，一个出错或恶意的服务器可以让 rcc 缓冲任意多的数据
- **0.3.37**: SH-01 第五批 + TERM-01 第二批。代码页回退策略定稿（[审查 78](docs/review/78-batch-review.md) 的 A4 / D5，见 [77](docs/77-code-page-fallback-policy.md)）：只在末尾一个字符不完整时仍按 UTF-8 处理，超过 32 KiB 被截断的中文输出不再整段变成乱码；回退候选只保留 `cmd.exe` 写出的控制台输出代码页（无控制台时为 OEM）和双字节的 OEM / ANSI 代码页，单字节代码页解出的文本后附一行说明；全部候选失败时去掉最后一个字节重试。测试套件不再开控制台窗口（[78](docs/78-test-suite-console-window.md)）：5 个取消用例改用无窗口的私有控制台并断言窗口数为 0，会启动进程的 9 个脚本在无控制台宿主下以无窗口方式重启（共用 `scripts/windowless.py`）。测试可维护性（[审查 78](docs/review/78-batch-review.md) 的 D3 + D4）：侧车回收断言拆成独立用例，两个隔离单测改为带子进程输出的断言
- **0.3.36**: STORE-02 第八批（侧车回收预检与错误可见性，[78](docs/review/78-batch-review.md) 的 B1 + B2）：无主 `.lock` 侧车回收前先 `symlink_metadata` + `files::linked` 预检，被换成链接或目录就跳过（不再只靠 `open()` 失败兜底）；`read_dir` 失败（除"目录还不存在"）改为返回 `Err(IO)`，不再"清理报告成功、残留没回收"；补两条隔离单测
- **0.3.35**: PERM-03 第八批（拒绝判定收敛，[78](docs/review/78-batch-review.md) 的 C1）：`finish` 里重复的 denied 判定收敛为唯一的 `failure(msg) -> { status, message, counter }`，审计状态与重复拒绝计数读同一处；`Tool denied: repeated …` 仍是"审计记 `denied`、计数既不加也不清"；补表驱动与审计文件两条单测
- **0.3.34**: 收口发布（补丁版本）：TERM-01 第一批 Windows 后台子进程不再开控制台窗口（五个进程创建点补 `CREATE_NO_WINDOW`，见 [75](docs/75-windows-console-window.md)）；文档 P0/P1 落地（[19-source-guide](docs/19-source-guide.md) 降级为历史快照 + 新增 [19b-module-map](docs/19b-module-map.md)，英文 README 补按键表 / 斜杠命令 / 本地编辑 / 工具参数 / Hooks / MCP，数字速览表头与测试口径统一，见 [79](docs/review/79-doc-quality-review.md)）；REL-02 打包补齐根目录 `LICENSE-MIT` / `LICENSE-APACHE` / `THIRD-PARTY.md` 与包内链接校验
- **0.3.33**: PERM-03 第七批（结果审计记录失败原因）：`status=failed` 的结果记录多一个 `message`（`audit_clamp` 截 256 字符 + `…`），`ok`/`denied`/`declined`/`cancelled`/`invalid_stop`/`budget_exhausted` 不带该字段；拒绝判定提成 `denied(msg)`；见 [74](docs/74-audit-failure-message.md)
- **0.3.32**: STORE-02 第七批（会话清理回收 `.lock` 侧车）：删会话时连带删 `<id>.lock`，真实清理末尾回收"合法 id + 无日志 + `try_lock` 成功"的无主侧车，`--dry-run` 与查询路径不动文件；输出文案与返回三元组不变；见 [73](docs/73-prune-lock-reclaim.md)
- **0.3.31**: SH-01 第四批（Windows Shell 输出代码页解码）：合法 UTF-8 走快路径，其余按控制台输出代码页 → OEM → ANSI 严格解码（`MB_ERR_INVALID_CHARS`），都失败才 lossy；`Output` 原始字节与截断计数不变；见 [72](docs/72-windows-output-codepage.md)
- **0.3.30**: SH-01 Shell 沙箱第三批（Linux 沙箱的临时目录）：`--sandbox` 命令的 `TMPDIR` / `TMP` / `TEMP` 指到 `<root>/.rcc-sandbox-tmp`（每问题创建、结束移除、残留复用），Landlock 下 `/tmp` 不可写的问题与 Windows 第二批同解；守卫升为平台无关的 `sandbox::Guard`，Windows 行为不变；Linux 规则、名字与 macOS 拒绝不变；见 [71](docs/71-linux-sandbox-tmpdir.md)
- **0.3.29**: SH-01 Shell 沙箱第二批（Windows 低完整性写隔离）：`--sandbox` 命令改以 Low 完整性运行（`CreateRestrictedToken` + `CreateProcessAsUserW`，无需管理员、零新依赖），授权 root 之外的写入被内核拒绝；root 的强制标签每个问题降一次、结束原样还原；`TEMP`/`TMP` 指到 `<root>\.rcc-sandbox-tmp` 让 `link.exe` 等工具链可用；结果首行 `sandbox: job-object+low-integrity`；msys/Cygwin 程序不能运行；Linux / macOS 不变；见 [70](docs/70-low-integrity-sandbox.md)
- **0.3.28**: SH-01 Shell 沙箱第一批：新增 `--sandbox`（仅可与 `--allow-shell` 同用），Windows 用 Job Object（512 MiB 作业内存 / 32 进程 / kill-on-close、CREATE_SUSPENDED + NtResumeProcess 无竞态分配），Linux 用 Landlock 写隔离（root 外写入拒绝），macOS 及其他平台拒绝；审批预览与结果首行显示 `sandbox: job-object` 或 `sandbox: landlock`；见 [69](docs/69-shell-sandbox.md)
- **0.3.27**: REL-01 真实模型验收重跑（OpenAI 协议）：`scripts/accept_real.py` 对第三方中转（One-API 兼容）端点 `gpt-6-astra` 全量 **11/11 passed**（R1–R11），`R9_compact_model_summary`、`R10_compact_model_summary_merge`、`R11_compact_model_summary_refresh` 首次真实通过；产品源码零改动，版本 `0.3.26` → `0.3.27`；见 [68](docs/68-real-acceptance-rerun.md)
- **0.3.26**: GitHub Actions 跨平台验证基座：新增 `.github/workflows/ci.yml` 在 `ubuntu-latest` / `macos-latest` 运行 `scripts/verify.py`（Ubuntu 额外 `coverage.py`）；修复测试在 `stdin.close()` 后调用 `communicate()` 的 POSIX `flush of closed file`（`tests/network.py::close_stdin`）；CI run `52941123764` 两平台通过，Ubuntu 覆盖率 8417/9095 = 92.55%；见 [67](docs/67-github-actions-matrix.md)
- **0.3.25**: PERM-03 第六批：`Read` 的 `Deny` 规则现在也会过滤 `Glob`/`Grep` 候选路径（命中即隐藏）；仅传播 Deny，`Read` 的 Allow 不充当搜索白名单；`Glob`/`Grep` 自身规则语义、`Read` 决策与 `Shell` 行为不变；见 [66](docs/66-read-deny-filter-search.md)
- **0.3.24**: HOOK-02 第三批：hook payload 截断时追加 `…[truncated]`（12 字符），总字符数仍为 env 1024 / stdin 3800；未超限或恰好等于上限不加标记；JSON 结构、16 KiB 字节上限与 hook 协议不变；见 [65](docs/65-hooks-truncation-marker.md)
- **0.3.23**: MCP-02 第三批：`MCP stderr:` 诊断输出条件扩展 `Timeout`/`Cancelled`（list/status/schema 的 `Error::{Timeout,Cancelled}` 与 MCP call 的 `CallFailure::{Timeout,Cancelled}`）；`Declined`/成功/用法错误仍不打印；捕获前 1 KiB + 后 1 KiB 与 ≤512 字符净化不变；见 [64](docs/64-mcp-stderr-timeout.md)
- **0.3.22**: MCP-02 第二批：stdio stderr 捕获由“仅 2 KiB 尾部”改为前 1 KiB + 后 1 KiB；输出截断时保留前 256 + ` ... ` + 后 253 字符（总长 ≤512）；触发条件仍仅 `Error::Protocol`/`CallFailure::Failed`，超时/取消仍不输出；见 [63](docs/63-mcp-stderr-head-tail.md)
- **0.3.21**: PERM-03 第五批：`phase:"result"` 审计记录新增 `approval`（`auto` = precheck 最终 Allow 跳过确认；`confirm` = 最终 Ask 走六位确认，是否批准看 `status`；`none` = 未通过 precheck/无记录）；`Registry.pending_approval` 按 `(Kind,target)` FIFO 入队/消费；见 [62](docs/62-approval-audit.md)
- **0.3.20**: PERM-03 第四批：审计文件 `<FILE>.lock` 跨进程锁与 `RCC_AUDIT_ROTATE_BYTES`（`1024..=1073741824`，0/缺省关闭）按大小轮转到 `<FILE>.1`（单备份）；预检写失败仍 fail-closed，结果写失败仅告警；见 [61](docs/61-audit-rotation.md)
- **0.3.19**: STORE-02 第六批：交互 `/sessions prune KEEP --dry-run` 预览旧会话清理，输出 `Would remove N sessions (kept K, skipped S busy)`，不删除 `.jsonl`；复用 `session::prune_dry_run` 与当前会话保护；Usage 为 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]`；默认真实删除不变；见 [60](docs/60-interactive-prune-dry-run.md)
- **0.3.18**: STORE-02 第五批：`rcc sessions prune KEEP --dry-run` 预览旧会话清理，输出 `Would remove N sessions (kept K, skipped S busy)`，不删除 `.jsonl`；与真实 `prune` 共用 `prune_mode` 并同样 `try_lock` 跳过忙碌会话；交互 `/sessions prune` 与默认真实删除不变；见 [59](docs/59-sessions-prune-dry-run.md)
- **0.3.17**: PERM-03 第三批：`TargetRule` 增加 `RuleSource`（`cli`/`project`/`user`），`Policy::explain_call` 在返回决策的同时返回最高优先级命中规则；`--rules-audit` 预检记录新增 `rule_source`（规则来源 / `base` / `repeated_denial`）与 `rule_match`（命中 pattern 或 `null`）；决策行为、结果审计与既有字段不变；见 [58](docs/58-rule-source-audit.md)
- **0.3.16**: STORE-02 第四批：`/export` 改用 `BufWriter` 分段流式写出 Markdown（头部 + 逐对 Question/Answer），`flush`/`drop`/`sync_all`，失败仍删除新建文件返回 `Export failed`；输出字节、`create_new` 防覆盖/链接、路径校验与 `--no-save` 行为不变；见 [57](docs/57-export-streaming.md)
- **0.3.15**: PERM-03 第二批：`--rules-audit` 预检记录增加 `phase:"precheck"`；`Registry::finish` 追加 `phase:"result"` 记录（`time_ms/tool/截断 target/status`），status 按 Outcome 映射 `ok/denied/declined/failed/cancelled/invalid_stop/budget_exhausted`；结果写入失败仅 stderr 告警 `Permission audit result failed`，不改变工具结果；不记录参数/结果正文；见 [56](docs/56-permission-result-audit.md)
- **0.3.14**: PERM-03 第一批：新增 `RCC_NO_USER_RULES` 开关；`1` 跳过用户级 `~/.rcc/rules.json`（不访问/校验，非法 JSON 也不阻塞），`0`/缺省保持原行为，其它值返回 `RCC_NO_USER_RULES must be 0 or 1` 联网前退出码 2；不影响 `--rules`/`--trust-rules` 与 CLI 硬下限；见 [55](docs/55-user-rules-disable.md)
- **0.3.13**: STORE-02 第三批：新增非交互 `rcc sessions prune KEEP`（0..=100000），复用 `session::prune(keep, None)` 清理当前目录旧会话；成功打印 `Removed N sessions (kept K, skipped S busy)`；非法参数 `USAGE` 退出码 2 且不删除；CLI 无当前会话保护、活跃会话仍由 `try_lock` 跳过；见 [54](docs/54-sessions-prune-cli.md)
- **0.3.12**: MCP-02 第一批：stdio 子进程 stderr 改为 `piped` 后台 drain，保留最多 2 KiB 尾部；仅 `Error::Protocol`/`CallFailure::Failed` 时输出净化后的 ≤512 字符 `MCP stderr:` 诊断（控制字符/空白折叠、UTF-8 lossy）；成功/超时/取消/拒绝路径不改变输出；退出码 `3`/错误枚举/工具语义不变；见 [53](docs/53-mcp-stderr.md)
- **0.3.11**: STORE-02 第二批：新增 `/sessions prune KEEP` 手动清理当前目录旧会话，最近优先保留 `KEEP` 个、当前会话始终保护、待删会话先 `try_lock` 跳过忙碌、不删 `.lock`/检查点/其它目录；输出 `Removed N sessions (kept K, skipped S busy)`；见 [52](docs/52-session-prune.md)
- **0.3.10**: STORE-02 第一批：新增 `/export PATH`，把当前内存问答以固定 Markdown 导出到新文件；`create_new` 拒绝覆盖/链接，路径支持空格；空路径 `Usage: /export PATH`、缺失父目录 `Export failed`；不修改原 JSONL/降级状态，`--no-save` 与降级会话可导出；见 [51](docs/51-session-export.md)
- **0.3.9**: FS-01 第一批：检查点先写 `.rcc-stage-<16位>` staging，`sync_all` 后 `persist_noclobber` 到 `rcc-<16位>` 最终名（`restore` 仍只接受合法 id），Unix 下同步目录项；`Plan::save` 在 `commit.lock` 内清理遗留 `.rcc-stage-*` 普通文件；补强杀持锁进程释放、只读目标拒绝、遗留 staging 清理与合法检查点保留回归；见 [50](docs/50-state-checkpoint-durability.md)
- **0.3.8**: CTX-01 续：`/compact model refresh` 显式刷新摘要（不带 `Previous summary` 重新生成，成功 `Model summary refreshed`，失败保留旧摘要/首次失败回退本地模板，无旧 pair 不调用模型）；`/context` 在摘要存在时追加 `summary_pairs/summary_tokens/summary_used`，由 `Selection.model`/`Stats.summary` 同源给出本次是否实际选中模型摘要；默认 `/context` 与 `/compact model` 行为不变；`accept_real.py` 新增 `R11_compact_model_summary_refresh`（凭据不入库，未实跑）；见 [49](docs/49-model-summary-refresh.md)
- **0.3.7**: CTX-01 续：`/compact model` 支持对已有摘要增量合并（上一摘要正文 + `upto..old_count` 新增旧 pair，`Previous summary:` 有界 prompt），成功推进 `upto`；无新 pair 时提示已覆盖且不发请求；合并失败保留上一份摘要（`keeping previous model summary`）；首次失败/无 key/Anthropic 路径与 `0.3.6` 一致；`accept_real.py` 新增 `R10_compact_model_summary_merge`（凭据不入库，未实跑）；见 [48](docs/48-model-summary-merge.md)
- **0.3.6**: L12 级联压缩：旧工具输出截短 → 本地模板摘录（完整 Q 时省略重复 `Objective`，长 Q 截断仍保留短 `Objective`）→ 显式 `/compact model` opt-in 模型摘要（单次无工具请求，输入/输出有界，缓存于 `Scope`，失败/无 key/超时/Ctrl+C 回退本地模板；摘要用量并入下一 Pair）；OpenAI/Anthropic 回环覆盖，真实模型未重跑；见 [47](docs/47-cascade-compaction.md)
- **0.3.5**: L11 搜索并行化：`files::project_until` 改用 `ignore::WalkBuilder::build_parallel()` + 自定义安全过滤/分层 `.gitignore` 规则缓存，保留预算/深度/编码语义；`Files` 按 key 排序，取消映射 `WalkState::Quit`，`seen`/`bytes`/`count` 原子；`search.rs` 的 200/100/200/32000 与 `files::LIMIT` 提常量纳入工具描述守卫；同 corpus 直调扫描三组 4.13–4.55×，五条 CLI 命令输出与 `0.3.4` 逐字节一致；见 [46](docs/46-search-parallel.md)
- **0.3.4**: L10 Skills 模型可发现：系统提示注入「名字 + 描述」索引（内置 + 用户，项目仅 `--trust-skills DIR`；未信任目录不出现）；新增 `Skill` 工具按名展开正文（按调用加载，不再预注入；结果 ≤32 KiB 并受上下文预算截短）；`/skills` 与 `/skill` 行为不变；编辑/Shell 下模型技能关闭，子代理不开放 `Skill`（同 MCP）；见 [45](docs/45-skills-discoverable.md)
- **0.3.3**: L9 `RCC.md` 默认注入：`--root DIR` 下根目录存在 `RCC.md` 时自动作为项目偏好发送；`RCC_NO_RCC=1` 关闭；`/doctor` 显示 `rcc_md=loaded source=... bytes=...`（或 `disabled` / `absent` / `invalid`）；解除与 `--allow-edit` 的互斥；拒绝链接/重解析点、非 UTF-8、NUL、空文件与 >16 KiB；`--root` 本身不授予工具权限（`rcc chat --root DIR` 不附授权时仍只开放空工具聊天）；`--trust-rcc` 仅作兼容；见 [44](docs/44-rcc-md-default.md)
- **0.3.2**: L8 工具描述能力化：七条工具 `description` 从约束导向改为“能力 / 何时用 / 怎么组合 / 注意事项”，每个参数带说明；逻辑、依赖、参数结构零改动；单测守上限、短语与数字跟随常量；真实模型 `accept_real.py` 重跑 8/8，R4 仍严格输出 `a=蓝色,b=红色`；见 [43](docs/43-tool-descriptions.md)
- **0.3.1**: 压缩摘录保真：`/compact` 的 Details 段用户原话优先逐字（固定上限 256 估算 token，不再跟随 `cap` 降到 4 个汉字）；极小预算放不下时回退旧 `cap` 摘录；答案仍按预算截断；见 [42](docs/42-compact-user-words.md)
- **0.3.0**: REL-01 真实模型验收（OpenAI 协议）：`scripts/accept_real.py` 对第三方中转（One-API 兼容）端点 8/8 通过——纯文本 / 单双工具 / 会话恢复 / 401 不泄露 key / 不可达端点失败闭合 / usage 捕获；rcc 第一次对接真实模型，minor 版本第一次因“真实可用”而跳；Anthropic 协议（验收受外部条件阻塞：HTTP 429/403）、Linux/macOS、CI 仍开；下一批 L8–L12 见 [41](docs/41-roadmap.md)
- **0.2.18**: 会话保存重试：`chat` 新增 `/save`，对 `0.2.13` 降级后的内存会话做一次人发起的重试落盘；首次创建失败则新建日志写入全部内存问答，续写失败则保留 `Log`（id/锁/已落盘字节）并对原日志追加未落盘问答；成功恢复常规落盘，失败保持降级且不改变退出码；非降级会话或 `--no-save` 只打印提示；见 [39](docs/39-session-save-retry.md)
- **0.2.17**: Hooks 链总时长预算：`.rcc/hooks.json` 顶层可选 `total_timeout_ms`（100..300000）封顶单次 Pre/Post/Stop hook 链累计耗时；实际超时取 `min(单 hook timeout, 剩余预算)`，耗尽返回 `hook chain total timeout exceeded`；Pre/Stop fail-closed，Post 只告警一条并停止该 tool 后续 Post hook；不跨同批多调用或跨事件共享；见 [38](docs/38-hook-total-timeout.md)
- **0.2.16**: 子代理用量归属：子代理内部请求的 token 与缺失计数通过 `Usage::merge` 汇入父 `/usage` 与持久化 Pair；不覆盖父 `last` 上下文统计，`-p` 行路径不受影响；见 [37](docs/37-subagent-usage.md)
- **0.2.15**: Hooks v0.3 输入改写：`PreToolUse` allow 输出可带 `updated_input`（同一工具参数对象；Mcp 为 arguments），多 hook last-wins；改写后用 `tools::parse` 重新解析并进入权限/审计/审批；非法改写整批阻断 `Hook blocked: invalid updated_input`；Post/Stop 忽略该字段；模型历史保留原参数；见 [36](docs/36-hook-input-rewrite.md)
- **已落地**: M1 离线 Agent 循环 → M2 OpenAI SSE 与只读快照 → M3 单文件编辑/检查点 → R21–R40 搜索与快照授权 → R61–R100 交互会话/预算/质量 → R101–R180 内联终端/上下文/双协议/技能 → R181–R200 可靠性复核 → R201–R220 MCP 演示 → `0.2.1` Shell v0（L1）→ `0.2.2` 权限判定内核（L2）→ `0.2.3` 上下文预警与结构化模板（L3）→ `0.2.4` 会话元数据（L4）→ `0.2.5` Hooks v0（L5）→ `0.2.6` 只读同步子代理（L6）→ `0.2.7` MCP stdio（L7）→ `0.2.8` 权限规则文件（PERM-01）→ `0.2.9` 搜索路径过滤（PERM-02）→ `0.2.10` 项目规则来源（PERM-03）→ `0.2.11` Hooks stdin/超时（HOOK-02）→ `0.2.12` 用户级规则（PERM-03）→ `0.2.13` 会话保存降级（STORE-02）→ `0.2.14` 权限审计日志（PERM-03）→ `0.2.15` Hooks v0.3 输入改写（HOOK-02）→ `0.2.16` 子代理 token 计入父用量（SUBAGENT-01）→ `0.2.17` Hooks 链总时长预算（HOOK-02）→ `0.2.18` 会话保存重试 `/save`（STORE-02）→ `0.3.0` 真实模型验收（REL-01）→ `0.3.1` 压缩摘录保真（CTX-01）→ `0.3.2` 工具描述能力化（L8）→ `0.3.3` `RCC.md` 默认注入（L9）→ `0.3.4` Skills 模型可发现（L10）→ `0.3.5` 搜索并行化（L11）→ `0.3.6` 级联压缩（L12）→ `0.3.7` 模型摘要增量合并（CTX-01 续）→ `0.3.8` 模型摘要刷新与可见性（CTX-01 续）→ `0.3.9` 状态目录检查点原子发布（FS-01 第一批）→ `0.3.10` 会话导出 `/export`（STORE-02 第一批）→ `0.3.11` 会话清理 `/sessions prune`（STORE-02 第二批）→ `0.3.12` MCP stderr 有界采集（MCP-02 第一批）→ `0.3.13` 会话清理 CLI `rcc sessions prune`（STORE-02 第三批）→ `0.3.14` `RCC_NO_USER_RULES` 用户规则禁用开关（PERM-03 第一批）→ `0.3.15` 工具审批/执行结果审计（PERM-03 第二批）→ `0.3.16` `/export` 流式写出（STORE-02 第四批）→ `0.3.17` 规则命中来源审计（PERM-03 第三批）→ `0.3.18` `sessions prune --dry-run`（STORE-02 第五批）→ `0.3.19` 交互 `/sessions prune --dry-run`（STORE-02 第六批）→ `0.3.20` 审计文件跨进程锁与按大小轮转（PERM-03 第四批）→ `0.3.21` 审批方式细分（PERM-03 第五批）→ `0.3.22` MCP stderr 前尾保留（MCP-02 第二批）→ `0.3.23` MCP stderr 超时/取消诊断（MCP-02 第三批）→ `0.3.24` Hook payload 截断标记（HOOK-02 第三批）→ `0.3.25` Read deny 自动过滤 Glob/Grep（PERM-03 第六批）→ `0.3.26` GitHub Actions 跨平台验证基座（REL-01 跨平台验证）→ `0.3.27` REL-01 真实模型验收重跑（OpenAI R1–R11 11/11）→ `0.3.28` SH-01 Shell 沙箱第一批（Windows Job Object / Linux Landlock 写隔离）→ `0.3.29` SH-01 Shell 沙箱第二批（Windows Low 完整性写隔离）→ `0.3.30` SH-01 Shell 沙箱第三批（Linux `TMPDIR` 重定向）→ `0.3.31` SH-01 Shell 沙箱第四批（Windows 输出代码页解码）→ `0.3.32` STORE-02 第七批（清理回收 `.lock` 侧车）→ `0.3.33` PERM-03 第七批（结果审计记录失败原因）
- **后续**: 按 [41 · 路线图](docs/41-roadmap.md) 排序——L8–L12 已全部落地；穿插 REL-01 剩余（Anthropic 协议 / Gitee CI 核对；OpenAI 真实 R1–R11 已由 0.3.27 覆盖，Linux/macOS 已由 GitHub Actions CI 覆盖）与 REL-02 许可；`0.4.0` = REL-01 全关或 Shell 沙箱落地；`1.0.0` = 许可 + 签名 + P1/P2 清零。MCP HTTP/SSE、HTTP 服务、大仓库流式搜索、类型状态机权限排在 0.4.0 之后

---

## 许可

本项目采用 **MIT OR Apache-2.0** 双许可，使用者可任选其一，需保留版权与许可声明：

- [LICENSE-MIT](LICENSE-MIT)
- [LICENSE-APACHE](LICENSE-APACHE)

Copyright (c) 2026 qixianchuan.

</details>

<p align="center">🦀 THINK · ACT · VERIFY · REPEAT · 纯 Rust，零 JVM 运行时</p>
