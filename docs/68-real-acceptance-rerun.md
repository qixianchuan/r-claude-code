# 68 · REL-01 真实模型验收重跑（OpenAI 协议 R1–R11）

日期：2026-12-31 · 版本：`0.3.27` · 平台：Windows x86_64 MSVC + HyperAI OpenAI 兼容端点

本批无产品代码改动。`0.3.26` 的跨平台 CI 已通过，但真实模型验收记录仍停留在 `0.3.2` 的 8/8，且 `R9`/`R10`/`R11` 这三个模型摘要用例从未实跑。本批用可用的 HyperAI OpenAI 兼容 key 对当前 release 二进制补跑 `scripts/accept_real.py` 全量 11 项，刷新 REL-01 证据。

## 范围

- 命令：`python scripts/accept_real.py`，环境 `RCC_PROVIDER=openai`、`OPENAI_MODEL=gpt-6-astra`、`OPENAI_BASE_URL=https://<relay-host>/v1`（第三方中转端点，地址脱敏）、`RCC_INCLUDE_USAGE=1`；脚本把 key 从所有输出中脱敏，不在仓库或文档中保存 key。
- 覆盖 `R1`–`R11`：配置解析、纯文本、单工具、双工具、会话恢复、错误 key 不泄露、不可达端点失败闭合、usage 捕获、`/compact model` 摘要、摘要增量合并、摘要刷新。
- `Cargo.toml` / `Cargo.lock`：`0.3.26` → `0.3.27`；产品源码与测试源码零改动。
- 文档：新增本记录与复核，更新 README、README.en、OPEN-ITEMS、路线图、验收、实施计划、源码导读、文档索引与 review 索引。

## 结果

```text
REL-01 provider=openai model=gpt-6-astra base=https://<host>/v1 cases=11

R1_doctor_offline                  PASS    4.0s  rcc_md=absent
R2_plain_prompt                    PASS    4.4s  answer='蓝色' stderr_lines=0
R3_single_tool                     PASS    7.8s  answer='蓝色'
R4_two_tools                       PASS    7.6s  answer='a=蓝色,b=红色'
R5_session_roundtrip               PASS    8.9s  log=s-YhNWA1P4MKdYK9vx pairs=3 recalled='甲 乙'
R6_bad_key_is_rejected_without_leak PASS    0.5s  HTTP 401: check credentials and access
R7_unreachable_endpoint_fails_closed PASS    2.1s  RequestFailed: check network, endpoint and TLS
R8_usage_is_recorded               PASS    2.0s  reported_tokens=4337 missing_requests=0
R9_compact_model_summary           PASS   16.8s  summary_ready=true mode=compact+model
R10_compact_model_summary_merge    PASS   45.8s  summary_merged=true mode=compact+model
R11_compact_model_summary_refresh  PASS   24.4s  summary_refreshed=true summary_used=true

11/11 passed
```

## 边界

- 这是单次真实运行记录，模型按 ID 路由到上游，输出仍有随机性；不保证每次运行时间与文本一致。
- 仅覆盖 OpenAI 兼容协议；同一 HyperAI key 的 Anthropic `/v1/messages` 返回 403（该分组不允许 `/v1/messages` dispatch），不能替代 Anthropic 协议验收。
- `accept_real.py` 不进 CI、真实 key 不进仓库；工程回归仍以回环模拟为主。
- 真实模型摘要质量、费用与长会话压缩效果仍未做系统评估；`R9`–`R11` 只验证流程、状态与用量归属。
- 远程 Gitee CI 结果仍未核对（REL-01 剩余项）。
