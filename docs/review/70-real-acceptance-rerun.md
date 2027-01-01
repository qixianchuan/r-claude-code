# 70 · REL-01 真实模型验收重跑复核（OpenAI 协议 R1–R11）

日期：2026-12-31 · 版本：`0.3.27` · 平台：Windows x86_64 MSVC + 第三方中转（One-API 兼容）OpenAI 端点

对应 [OPEN-ITEMS](../OPEN-ITEMS.md) 的 **REL-01** 剩余项“真实模型重跑含 R9/R10/R11”。当前真实模型记录为 `0.3.2` 的 OpenAI 协议 8/8；`R9`/`R10`/`R11` 仅做过离线回环，从未实跑。本批使用第三方中转（One-API 兼容）端点的凭据对当前版本补跑全量 `accept_real.py`，不修改产品逻辑。

## 改前评审

### 范围

- 运行 `scripts/accept_real.py` 全量 `R1`–`R11`，使用 `RCC_PROVIDER=openai`、`OPENAI_MODEL=gpt-6-astra`、`OPENAI_BASE_URL=https://<relay-host>/v1`（第三方中转端点，地址脱敏）、`RCC_INCLUDE_USAGE=1`。
- 不把 key 写入仓库、文档或日志；脚本自身将 key 与 `sk-...` 形态字符串脱敏。
- `Cargo.toml` / `Cargo.lock`：`0.3.26` → `0.3.27`。
- 文档：新增设计/复核记录，同步 README、README.en、OPEN-ITEMS、路线图、验收、实施计划、源码导读、文档索引与 review 索引。

### 决策

1. **先补真实验收证据，不伪装 Anthropic**：当前凭据只验证过 OpenAI 端点；Anthropic 协议验收受外部条件阻塞（HTTP 429/403），因此本批只关闭“OpenAI 真实重跑含 R9/R10/R11”，不关闭 Anthropic 协议。
2. **不改产品代码**：11 项直接通过；如有失败再单独立项修复，避免为测试而改动实现。
3. **密钥零落盘**：key 只从本机会话内解码后注入子进程环境，不写文件、不出现在提交或文档；脚本输出经 `redact`，验收记录只保留脱敏后的案例结果。
4. **版本仍按 patch 递增**：`0.3.27` 记录这次验收批次，保持每批一个版本、提交历史可追溯。

### 风险

1. **模型输出随机性与供应商波动**：真实模型可能因限流/路由模型变化导致失败；以本次记录为准，不保证逐次一致。
2. **费用与时间**：11 项真实调用耗时约 2 分钟（首次运行约 6 分钟）；如遇限流应停止而不是重试风暴。
3. **误判覆盖面**：只证明一家 OpenAI 兼容中转；不覆盖 Anthropic、其他供应商、真实长会话摘要质量。
4. **密钥泄露**：key 不出现在仓库/提交；已在本机会话中暴露的 key 建议轮换。

### 验收口径

- `accept_real.py` 全量通过并记录每项结果；不出现 key 或明文 token。
- 本地 `verify.py`/`coverage.py` 通过；版本 `0.3.27` 实际回填；feat + docs 英文提交并 push（先 Gitee 后 GitHub）。

## 改后复核

日期：2026-12-31 · 基线 `7ebbb9e9`（`0.3.26`）。

### 逐项核对

| 项 | 结果 |
|---|---|
| 真实验收全量 | `python scripts/accept_real.py`：**11/11 passed**（R1–R11 全 PASS），无 FAIL/UNKNOWN；key 在输出中已脱敏 |
| R1–R8 回归 | `R1_doctor_offline` PASS；`R2_plain_prompt` PASS（`answer='蓝色'`、`stderr_lines=0`）；`R3_single_tool` PASS；`R4_two_tools` PASS（`a=蓝色,b=红色`）；`R5_session_roundtrip` PASS（`pairs=3 recalled='甲 乙'`）；`R6_bad_key_is_rejected_without_leak` PASS（HTTP 401，无 key 泄露）；`R7_unreachable_endpoint_fails_closed` PASS；`R8_usage_is_recorded` PASS（`reported_tokens=4337 missing_requests=0`） |
| R9–R11 首次实跑 | `R9_compact_model_summary` PASS（`summary_ready=true mode=compact+model`）；`R10_compact_model_summary_merge` PASS（`summary_merged=true mode=compact+model`）；`R11_compact_model_summary_refresh` PASS（`summary_refreshed=true summary_used=true`） |
| 产品代码 | 无 `src/` 改动；仅 `Cargo.toml`/`Cargo.lock` 版本号 `0.3.26` → `0.3.27` |
| 本地回归 | `verify.py` 通过：Rust 119（108 单测 + 11 离线集成）+ Python 220 = 339（Debug/Release 各 `Ran 220 tests ... OK`）；`coverage.py` 通过：**8424/9102 = 92.55%** |
| 版本与 Release | `Cargo.toml`/`Cargo.lock`/`rcc --version` 均为 `0.3.27`；`rcc.exe` **10,777,600 字节（10.28 MB）**（与 `0.3.26` 相同） |
| 文档同步 | 新增 `docs/68-real-acceptance-rerun.md`；同步 `docs/OPEN-ITEMS.md`、`docs/02-plan.md`、`docs/03-acceptance.md`、`docs/19-source-guide.md`、`docs/41-roadmap.md`、`docs/README.md`、`docs/review/00-index.md`、`README.md`、`README.en.md` |

### 结论

无阻塞问题，可提交推送。REL-01 的“真实模型重跑含 R9/R10/R11”关闭；仍剩 Anthropic 协议真实 8 例与 Gitee CI 结果核对。非阻塞观察：本次只验证一家 OpenAI 兼容中转与单次运行，摘要质量/费用/长会话效果未评估。

### 实测输出

- `accept_real.py`：`11/11 passed`（见 [68](../68-real-acceptance-rerun.md)）。
- 本地 `verify.py`：Rust 108 单测 + 11 离线集成、Python Debug/Release 各 220 项通过；`rcc --version` = `rcc 0.3.27`；`Length 10777600`。
- 本地 `coverage.py`：`Coverage gate passed: 8424/9102 lines; required 85.0%`。
