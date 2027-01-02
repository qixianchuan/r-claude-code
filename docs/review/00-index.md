# 代码审查索引

## UserPromptSubmit hook · 0.3.61

基线 `749afe8`（`0.3.60`）。HOOK-02：新增第四个 hooks 事件 `UserPromptSubmit`，在模型请求前按既有严格 JSON 决策协议放行/拒绝用户输入；block/非零退出/超时/截断/非法 JSON fail-closed，不发起模型请求也不保存本轮（`-p` 退出 2，chat 提示后继续）；`matcher` 只接受省略/`*`，事件 JSON 为 `{"event":"UserPromptSubmit","prompt":"..."}`，共享问题内 `total_timeout_ms` 预算；只放行/拒绝，不改写/不附加上下文。

| 专题 | 结论 |
|---|---|
|[107 UserPromptSubmit hook 复核](107-user-prompt-submit-hook.md)|Rust 164 单测 + 11 集成 = 175、Python 265（12 文件）、合计 440、覆盖率 11824/12633 = 93.60%、Release `rcc 0.3.61` 10,829,312 字节（10.33 MiB）；新增 1 单测 + 3 e2e；默认无信任/未配置零变化；边界：不改写/不附加上下文、同步执行、子代理不触发、未实测 Unix 与真实模型|

## Read 规则的 ask 审批 · 0.3.60

基线 `7e85cde`（`0.3.59`）。PERM-03：规则文件的 `ask` 此前只覆盖 Edit/Write/Shell/Mcp/Subagent，`Read` 写 `ask` 在加载时即被拒绝，`**/.env` 这类“可读但每次都该让人看见”的文件只能整类 deny 或整类放行；本批把 `ask` 扩到 `Read`：命中时在读取前打印 `READ <path>` 并六位确认，`!` 记入本问题内的精确调用记忆（之后仍打印 `READ` 行但不再询问），拒绝返回 `Declined` 且不读，Esc 取消本组其余调用；`read_batch` 第一遍只预检非 Ask 调用，Ask 调用在确认循环内先 precheck 再确认（审计 `approval` 如实记 `confirm`/`remembered`），通过后才并行执行；`Glob`/`Grep`/`Skill` 仍拒绝 `ask`，Deny > Ask > Allow、CLI 硬下限、默认 `--allow-read` 行为与输出不变。

| 专题 | 结论 |
|---|---|
|[106 Read 规则的 ask 审批复核](106-read-ask-rules.md)|Rust 163 单测 + 11 集成 = 174、Python 262（12 文件）、合计 436、覆盖率 11719/12519 = 93.61%、Release `rcc 0.3.60` 10,832,896 字节（10.33 MiB）；新增 2 单测 + 2 e2e；修前基线加载规则即拒绝 `Read` 的 `ask`（联网前退出码 2）；e2e 发现整组预检把同批记忆调用提前记成 `confirm`，改为 Ask 调用延后预检后修正|

## Shell 可选 stdin · 0.3.59

基线 `c046f8f`（`0.3.58`）。SH-01：Shell 工具此前 stdin 固定为 null，模型只能把数据拼进命令行（经过 shell 引号/转义解析、占用 4096 字节命令上限）或落临时文件；本批给 `Shell` 加可选 `stdin` 文本（≤16384 字节、无 NUL，联网前校验），经 `shell::run_with_env_input` 的管道写线程一次性写入子进程；预览在 `$ <command>` 后新增 `stdin <shown>` 行（转义、512 字符截断并附字节数）；`--sandbox` 下所有平台统一在打印预览前拒绝（`Shell stdin is not supported under the sandbox`，Windows 启动器无 stdin 管道）；`hook_input`、规则 `target`、连续拒绝计数与审批标签仍只看 `command`，`allow-always` 记忆键含 `stdin`；不带 `stdin` 的调用路径逐字节不变。

| 专题 | 结论 |
|---|---|
|[105 Shell 可选 stdin 复核](105-shell-stdin.md)|Rust 161 单测 + 11 集成 = 172、Python 260（12 文件）、合计 432、覆盖率 11603/12396 = 93.60%、Release `rcc 0.3.59` 10,872,832 字节（10.37 MiB）；新增 1 单测 + 2 e2e；修前基线把 `stdin` 当未知字段、联网前退出码 3；Windows `sort` 对 LF 管道输入输出 `???`（纯 Python 复现），用例用 CRLF|

## Mcp 规则按参数约束 · 0.3.58

基线 `b4c18d8`（`0.3.57`）。PERM-03：`Mcp` 规则此前只匹配完整工具名，`allow` 某工具等于自动批准它的所有参数，文档把它列为边界；本批给规则 `RawRule` 加可选 `arguments` 对象（仅 `Mcp`，1..8 个「参数名 → glob」，名称 1..64 字节、glob 1..512 字节、无 NUL、可编译，值必须是字符串），解析进 `TargetRule.arguments`；`TargetRule::matches` 先按工具名 glob 命中，再把 `hook_input` 的 canonical JSON 参数按名字取标量做文本匹配：字符串原样、数字/布尔按 JSON 文本、`null`/数组/对象永不匹配；列出的每个参数都必须存在且命中，未列出的参数忽略。只有名称与全部参数约束同时命中的规则才参与 Deny > Ask > Allow 合并，`explain_call`/`matched_rules`/`rule_match` 口径不变；CLI 下限、Deny 优先、重复拒绝计数、审批预览、`allow-always` 记忆与结果审计 `reason` 均未改动；隐式项目 deny 规则同样可用，非法规则仍联网前退出码 2。

| 专题 | 结论 |
|---|---|
|[104 Mcp 规则按参数约束复核](104-mcp-argument-rules.md)|Rust 160 单测 + 11 集成 = 171、Python 258（12 文件）、合计 429、覆盖率 11479/12271 = 93.53%、Release `rcc 0.3.58` 10,785,792 字节（10.29 MiB）；新增 1 单测 + 1 e2e + 8 条非法单测用例 + 4 条非法 e2e；修前 0.3.57 基线 `b4c18d8` 新 e2e `Ran 1 test in 2.513s`、`FAILED (failures=1)`、`AssertionError: 2 != 0 : Invalid rules file`（`tests/mcp_stdio.py:369`，基线把 `arguments` 当未知字段拒绝、退出码 2）；实现期修正 apply_patch 锚点在 cargo fmt 重排后失配改用 node:fs、`Glob` 需 `globset::Glob` 与 match 臂类型统一、4 处 `assert_eq` 漏 `!`、版本升级后 `Cargo.lock` 需一次非 `--locked` 构建；边界：只按参数名 + 标量文本匹配、不解析语义、不进审计、不改 `Ask` 的确认文案与 `allow-always` 键（仍按完整参数串）、未实测 Unix 与真实模型|

## 子代理继承 RCC.md 项目偏好 · 0.3.57

基线 `3bef4cb`（`0.3.56`）。SUBAGENT-01：`Registry::readonly_child` 此前硬编码 `instructions: None`，父请求以 `Project preferences from RCC.md` 开头而子请求只有 `prompt`；本批改为 `instructions: self.instructions.clone()`，子代理内层 `try_run` 仍经 `context::fit(body, History::default(), window, instructions, skills)` 组装请求，`instructions` 存在时生成与父相同的偏好用户消息再接 `prompt`，`skills` 仍为 `None` 不追加技能索引；父未加载（无 `RCC.md`、未传 `--root` 或 `RCC_NO_RCC=1`）时子请求仍恰为 `[{"role":"user","content":"<prompt>"}]`。不重新读取磁盘、不新增开关、不扩权限：子注册表只读规则、独立拒绝计数、`Hooks::empty()`、`Bridge::empty()`、审批/审计/预算与 `/usage` 口径均未改动。

| 专题 | 结论 |
|---|---|
|[103 子代理继承 RCC.md 项目偏好复核](103-subagent-project-preferences.md)|Rust 159 单测 + 11 集成 = 170、Python 257（12 文件）、合计 427、覆盖率 11324/12115 = 93.47%、Release `rcc 0.3.57` 10,795,520 字节（10.30 MiB）；新增 1 单测 + 1 e2e；修前 0.3.56 基线 `3bef4cb` 新 e2e `Ran 1 test in 2.352s`、`AssertionError: Lists differ: ['user'] != ['system', 'user', 'user']`（`tests/subagent.py:92`）；实现期修正 e2e 夹具 `Subagent.cli` 缺 `env` 参数、mock 请求累积需在第二次运行前清空、版本升级后 `Cargo.lock` 需一次非 `--locked` 构建更新；边界：继承的是父问题开始时的 `RCC.md` 快照、偏好只是上下文不扩权限、技能索引/Hooks/MCP/父历史仍不进入子代理、未实测 Unix 与真实模型|

## PreToolUse 改写链的输入衔接 · 0.3.56

基线 `cbf4ec3`（`0.3.55`）。HOOK-02：同一调用的多个匹配 `PreToolUse` hook 依次执行，`pre_tool_use_inner` 以原始 `hook_input` 为 `current`，每个 `updated_input` 经 `main` 的 `normalize` 回调按原工具（MCP 用完整工具名）`tools::parse` 再映射为 `hook_input` 后更新 `current`，后续 hook 的事件 JSON 与环境变量 payload 都基于最新规范化输入；中间非法改写立即返回 `invalid updated_input`，后续 hook 不再运行、当前调用 `Hook blocked: invalid updated_input`、同批其它调用既有 `batch skipped` 文案，且不进入权限/审计/审批/执行与拒绝计数。单改写/无改写不变；`PostToolUse`/`Stop` 仍忽略改写，`block` 优先；末尾 `effective` 重解析保留作防御校验；`pre_tool_use`/`pre_tool_use_with_timeout` 仅在测试构建保留旧 last-wins 包装。

| 专题 | 结论 |
|---|---|
|[102 PreToolUse 改写链输入衔接复核](102-chained-hook-input.md)|Rust 158 单测 + 11 集成 = 169、Python 256（12 文件）、合计 425、覆盖率 11298/12088 = 93.46%、Release `rcc 0.3.56` 10,796,544 字节（10.30 MiB）；新增 1 单测 + 1 e2e；修前 0.3.55 基线 `cbf4ec3` 新 e2e `Ran 1 test in 2.299s`、`AssertionError: 'Hook blocked: stale input' != 'BBB'`（`tests/hooks.py:196`）；实现期修正 clippy `very complex type used. Consider factoring parts into `type` definitions`（`src/hooks.rs:226`，引入 `RewriteNormalizer` 别名）；边界：同批多调用不共享改写链、失败前 hook 副作用不可撤回、无冲突检测、未实测 Unix 与真实模型|

## 同一问题内 allow-always 审批记忆 · 0.3.55

基线 `b6742bc`（`0.3.54`）。PERM-03：交互确认新增 `!` 后缀，`Registry.remembered_approvals` 只在当前用户问题按精确调用键（排除调用 ID）记住；`precheck` 仅在最终 `Ask` 且通过审计/连续拒绝/策略拒绝后查询，命中记 `approval:"remembered"` 并跳过确认输入、仍输出预览；首次 `Always` 记 `confirm`，`Once` 不记住；`Deny`/CLI 下限/重复拒绝/审计失败不被越过，新问题/新进程/只读子代理清空，CLI 直接审批仍一次性。

| 专题 | 结论 |
|---|---|
|[101 同一问题内 allow-always 审批记忆复核](101-allow-always-approval.md)|Rust 157 单测 + 11 集成 = 168、Python 255、合计 423、覆盖率 11216/12001 = 93.46%、Release `rcc 0.3.55` 10,842,624 字节（10.34 MiB）；新增 3 单测 + 1 e2e；修前 0.3.54 基线新 e2e `AssertionError: 5 != 3`（旧提示五次均询问）；实现期修正新单测 clippy `slice::from_ref`；未实测真实 TTY 按键级流程、Unix 与真实模型|

## 拒绝结果原因入审计 · 0.3.54

基线 `728cb73`（`0.3.53`）。PERM-03：结果审计对 `status:"denied"` 增加封闭 `reason` 字段，区分 `base_deny` / `rule_deny` / `repeated_denial` / `audit_failed` / `read_unavailable` / `execution_deny`；预检记录、其他结果状态与 denied 无 `message` 不变，拒绝原因与计数器同源。

| 专题 | 结论 |
|---|---|
|[100 拒绝结果原因入审计复核](100-result-denial-reason.md)|Rust 154 单测 + 11 集成 = 165、Python 254、合计 419、覆盖率 11035/11812 = 93.42%、Release `rcc 0.3.54` 10,813,440 字节（10.31 MiB）；新增 2 单测并扩展 1 单测 + 1 e2e；实现期修正 e2e 工具调用顶层 index 构造；未实测 Unix、audit_failed 瞬时恢复与生产防御性拒绝路径|

## Shell 合并输出总量上限 · 0.3.53

基线 `e6acb8a`（`0.3.52`）。SH-01：一次 Shell/hook 命令的 stdout 与 stderr 共享 4 MiB 合并读取上限（每块 8 KiB 原子计数），超过即停止读取并终止进程树，返回 `Shell output exceeded 4 MiB; process tree terminated`（hook 为 `hook output exceeded 4 MiB`）；恰好 4 MiB 成功，4 MiB 以内仍按每流 32 KiB 保留并标截断；快速退出在 join 后复检，已返回的取消/超时不被覆盖；Pre/Stop fail-closed 与 Post 只告警不变。

| 专题 | 结论 |
|---|---|
|[99 Shell 合并输出总量上限复核](99-shell-output-cap.md)|Rust 152 单测 + 11 集成 = 163、Python 253、合计 416、覆盖率 10835/11612 = 93.31%、Release `rcc 0.3.53` 10,793,984 字节（10.29 MiB）；新增 3 单测 + 3 e2e；实现期无产品逻辑修正；未实测 Unix、沙箱洪泛与 Post/Stop 输出上限 e2e|

## 子代理可选 description 标签 · 0.3.52

基线 `582a0eb`（`0.3.51`）。SUBAGENT-01：`Subagent` 新增可选 `description` 短标签（trim 后非空、≤120 Unicode 字符、无控制字符），出现在 schema、`wire_args` 与 Ask 审批预览的 `description <已转义标签>` 行；权限匹配、拒绝计数、Hook 输入、审批 token 与子代理 prompt 仍只认 `prompt`，标签不发送给子模型。

| 专题 | 结论 |
|---|---|
|[98 子代理可选 description 标签复核](98-subagent-description.md)|Rust 149 单测 + 11 集成 = 160、Python 250、合计 410、覆盖率 10713/11489 = 93.25%、Release `rcc 0.3.52` 10,799,616 字节（10.30 MiB）；新增 1 个 Rust 单测并增强解析、权限与 e2e 断言；实现期修正单测 registry 参数与 `THIRD-PARTY.md` 头行；未实测 Unix 与真实模型标签产出|

## 同一问题内共享 hook 总预算 · 0.3.51

基线 `d6a07f0`（`0.3.50`）。HOOK-02：`total_timeout_ms` 从每条 Pre/Post/Stop 链独立计时改为同一用户问题内全部 hook 事件与同批多调用共享；`Hooks` 持有 `ChainBudget`（`Option<Arc<Mutex<Duration>>>`），`timeout()` 截短、`consume()` 只扣 hook 实际运行时长、`check()` 在耗尽时报错；未设置仍不限，校验范围 100..=300000 不变；Pre/Stop fail-closed、Post 单条告警语义不变。

| 专题 | 结论 |
|---|---|
|[97 同一问题内共享 hook 总预算复核](97-shared-hook-budget.md)|Rust 148 单测 + 11 集成 = 159、Python 250、合计 409、覆盖率 10601/11376 = 93.19%、Release `rcc 0.3.51` 10,833,920 字节（10.33 MiB）；新增 2 单测 + 2 e2e（同批共享、Pre/Post 共享）；实现期修正 rustfmt 折行与 e2e 工具结果断言类型；未实测 Unix 与并行 hooks|

## 会话另存快照与按路径恢复 · 0.3.50

基线 `9b07fc2`（`0.3.49`）。STORE-02：`/save PATH` 把当前问答以临时文件 + `sync_all` + `persist_noclobber` 原子新建快照（拒绝覆盖、空会话、`--no-save` 与缺失父目录）；`Session::resume` 对合法 16 位 id 走标准加载，否则按路径 `load_path`（校验 meta.id/version/cwd，侧车锁标准会话为 `<id>.lock`、其它路径为 `<PATH>.lock`）；`Log.path` 使恢复后追加写回快照而原日志不变；快照不进 `/sessions`、不被 `prune` 清理。

| 专题 | 结论 |
|---|---|
|[96 会话另存快照与按路径恢复复核](96-session-save-as.md)|Rust 146 单测 + 11 集成 = 157、Python 248、合计 405、覆盖率 10542/11310 = 93.21%、Release `rcc 0.3.50` 10,785,280 字节（10.28 MiB）；新增 5 个 e2e（含含空格路径、拒绝覆盖/`--no-save`/空会话/缺父目录、降级会话与外改日志救援、路径锁忙碌）；实现期修正 cargo fmt 折行、成功输出改 stdout 断言、Windows `Path.resolve` 前缀改用 `os.path.samefile`；未实测掉电与非 Windows|

## MCP 握手与列表阶段 ESC 取消 · 0.3.49

基线 `f2564bc`（`0.3.48`）。MCP-02：`request` 新增 `interactive` 开关并抽出 `request_cancelable`（`biased` 取消 → Ctrl+C → timeout）；在增强终端 `Bridge::call` 的 `call_stdio` 路径中，初始化握手与分页 `tools/list` 响应 ESC，取消返回 `CallFailure::Cancelled` 并以 130 退出、沿用 200 ms 后结束子进程树；CLI、启动期发现、`-p` 与非 TTY 保持非交互，`call_tool` 与 close 行为不变；握手/列表取消不发送 `notifications/cancelled`。

| 专题 | 结论 |
|---|---|
|[95 MCP 握手与列表阶段 ESC 取消复核](95-mcp-handshake-esc.md)|Rust 145 单测 + 11 集成 = 156、Python 243、合计 399、覆盖率 10337/11101 = 93.12%、Release `rcc 0.3.49` 10,822,144 字节（10.32 MiB）；单测 `request_cancellation_preempts_handshake_and_list_waits` 锁定取消优先与完成优先；修前握手/列表仅监听 Ctrl+C 与 timeout；未新增 PTY e2e|

## F2 粘贴超限整笔回滚 · 0.3.48

基线 `49d2985`（`0.3.47`）。TERM-01：进入 F2 粘贴模式时快照当前草稿；F2 内任一插入使 UTF-8 总字节超过 65536 时整笔恢复为进入前草稿并忽略后续插入，直到 Enter 清掉溢出提示（第一次 Enter 不提交不换行）；非 F2 括号粘贴保持原子拒绝并保留草稿。

| 专题 | 结论 |
|---|---|
|[94 F2 粘贴超限整笔回滚复核](94-f2-paste-overflow.md)|Rust 144 单测 + 11 集成 = 155、Python 243、合计 398、覆盖率 10297/11059 = 93.11%、Release `rcc 0.3.48` 10,856,448 字节（10.35 MiB）；单测 `paste_mode_overflow_restores_pre_paste_text` 与 `paste_mode_overflow_discards_edits_and_atomic_paste_alike` 锁定整笔回滚与溢出后忽略插入；修前 F2 内逐键超限后保留 65534 字节前缀|

## Subagent 规则 `ask` 审批 · 0.3.47

基线 `a3ffdf2`（`0.3.46`）。PERM-03：`Subagent` 规则允许 `ask`；当 `decision_call` 为 `Ask` 时，主执行分支在子代理启动前打印有界、转义后的 prompt 预览（最多 512 字符，超出附原 UTF-8 字节数）并要求六位确认；默认 `--allow-subagent` 的 `Allow` 不打印也不询问；拒绝为 `Outcome::Failed("Declined")` 且不发出子请求，子代理仍不可递归；`Read`/`Glob`/`Grep`/`Skill` 继续拒绝 `ask`。

| 专题 | 结论 |
|---|---|
|[93 Subagent 规则 ask 审批复核](93-subagent-ask-rules.md)|Rust 142 单测 + 11 集成 = 153、Python 243（`subagent` 7）、合计 396、覆盖率 10259/11022 = 93.08%、Release `rcc 0.3.47` 10,855,936 字节（10.35 MiB）；单测 `subagent_ask_rules_match_prompts_without_changing_the_child` 与 e2e `test_subagent_ask_rule_requires_confirmation` 锁定 Ask/Allow 匹配、批准三步请求与拒绝零子请求；首次 verify 因 fmt 失败，`cargo fmt` 后全绿|

## 会话按龄清理 --older-than DAYS · 0.3.46

基线 `102aabc`（`0.3.45`）。STORE-02：`rcc sessions prune` 与交互 `/sessions prune` 新增可选 `--older-than DAYS`（`1..=36500`），与 `--dry-run` 在 KEEP 后任意顺序；只删最后一条记录 `at` 严格早于 `now - DAYS × 86_400_000` 的候选，仍保留最新 KEEP 个与当前会话、忙碌跳过；不传时行为不变，不引入自动过期。

| 专题 | 结论 |
|---|---|
|[92 会话按龄清理复核](92-session-prune-older-than.md)|Rust 141 单测 + 11 集成 = 152、Python 242（`session` 50）、合计 394、覆盖率 10214/10965 = 93.15%、Release `rcc 0.3.46` 10,800,128 字节；CLI/交互、dry-run/真实、非法值退出码 2 与 KEEP+年龄双重过滤均由单测 `prune_older_respects_age_cutoff_and_keep` 与 e2e `test_sessions_prune_older_than_days` 锁定|

## 审计日志多代轮转 · 0.3.45

基线 `08961ca`（`0.3.44`）。PERM-03：`--rules-audit FILE` 新增 `RCC_AUDIT_ROTATE_GENERATIONS`（`1..=16`，缺省 `1`）多代轮转，轮转前预校验全部备份槽（链接/目录拒绝且不修改文件），删除 `.N` 后逆序改名 `FILE.index → FILE.(index+1)`，不压缩。

| 专题 | 结论 |
|---|---|
|[91 审计日志多代轮转复核](91-audit-multi-generation-rotation.md)|Rust 140 单测 + 11 集成 = 151、Python 241、合计 392、覆盖率 10110/10867 = 93.03%；`RCC_AUDIT_ROTATE_GENERATIONS=1..=16` 默认 1 兼容单备份，非法值 `0/17/x` 联网前退出 2；新单测三代偏移与目录槽拒绝、e2e `test_rules_audit_multi_generation_rotation`|

## 全量命中规则枚举 · 0.3.44

基线 `6e30e08`（`0.3.43`）。PERM-03：预检审计新增附加字段 `rule_matches`，按加载顺序（user → cli → project）列出本次调用匹配的全部 target rule（`source` / `decision` / `match`）；`rule_source` / `rule_match` 仍只记最高优先级胜出者，base Deny 与 `repeated_denial` 仍列语法命中，`Glob`/`Grep` 调用级为空数组，result 记录不含该字段。

| 专题 | 结论 |
|---|---|
|[90 全量命中规则枚举复核](90-rule-hit-enumeration.md)|Rust 139 单测 + 11 集成 = 150、Python 240、合计 390、覆盖率 10055/10811 = 93.01%；`rule_matches` 始终出现（无命中为 `[]`），顺序 = 加载顺序；新增 Rust 单测与 `tests/rules.py` e2e（三来源全量枚举、base/Glob 空数组、result 不含字段）|

## 文档轮 3（README 中英文提升） · 0.3.43

基线 `1d3ae7d`（`0.3.42`）。中英文 README 与索引层同步 0.3.43 最终数字（Rust 138 单测 + 11 集成、Python 239、覆盖率 92.97%）；修正过时表述与断句，英文 Known boundaries 补齐权限规则 v1 与取消边界两条。

| 专题 | 结论 |
|---|---|
|[89 文档轮 3 复核](89-readme-round-3.md)|中英文 README 与索引同步最终数字（Rust 149、Python 239、合计 388、覆盖率 92.97%）；修正 14 项过时陈述与残缺句；英文 Known boundaries 补齐权限规则 v1 与取消边界；链接 180 文件 1369 条 0 断链|

## 项目规则 deny-only 自动发现 · 0.3.43

基线 `1d3ae7d`（`0.3.42`）。PERM-03 的「隐式项目规则自动发现」以 deny-only 形态落地：`--root` 自动发现 `DIR/.rcc/rules.json`，只接受 deny 规则（allow/ask 须显式 `--trust-rules`）；`RCC_NO_PROJECT_RULES` 开关与非法值联网前失败闭合。

| 专题 | 结论 |
|---|---|
|[88 项目规则自动发现复核](88-project-rules-auto-discovery.md)|`--root` 自动发现生效且来源审计为 `project`；发现路径 allow/ask 启动即拒；显式信任整体接管发现；code review 修正 `chat` 入口在 `--trust-rules` 下仍跑自动发现的问题并补 e2e；Rust 138 单测 + 11 集成、Python 239、覆盖率 92.97%；`doctor` 与直跑路径未接入、不向上遍历父目录|

## 第三方许可全文收录 · 0.3.42

基线 `a9d3589`（`0.3.41`）。REL-02 的「各 crate 许可全文」以 `licenses/` 旁车补上最后一个缺口：registry 无许可文件的 3 个 crate 收录 7 份正文并 SHA-256 锚定，`third_party.py` 失败闭合校验并新增 `--check`，`THIRD-PARTY.md` 达到 196/196 全覆盖。

| 专题 | 结论 |
|---|---|
|[87 第三方许可全文收录复核](87-third-party-license-texts.md)|196 crate 正文全覆盖（缺失 3→0、正文块 111→113）；winapi 文本与 registry 同源产物逐字节一致、r-efi 取 SPDX/gnu.org canonical 来源；旁车哈希/表达式/陈旧条目不符一律拒绝生成；src 零改动、Rust 135 单测 + 11 集成、Python 237、覆盖率 92.82%；代码签名与发行附件仍开放|

## 取消竞态专测 · 0.3.41

基线 `ee5aac5`（`0.3.40`）。CR-008 的三个取消竞态窗口此前没有专测；本批以探针定论信号锁存语义后补齐三测，产品源码零改动，CR-008 关闭。

| 专题 | 结论 |
|---|---|
|[86 取消竞态专测复核](86-cancel-race-tests.md)|探针证实 tokio 信号锁存：审批阻塞读 / Edit 提交等同步段期间的 Ctrl+C 在下一个 await（biased 信号优先）交付；三专测钉死 exit 130 与副作用边界（提交完整+检查点留存 / 文件不变+无检查点 / 只读批请求数 1）；Rust 135 单测 + 11 集成、Python 237、覆盖率 92.82%；TTY Esc 与 Stop hook / MCP 取消未覆盖|

## 检查点发布失败闭合 · 0.3.40

基线 `bffdac9`（`0.3.39`）。`0.3.39` 让 `sync_dir` 的成败可观测；本批让失败改变结果——`Plan::save` 发布段抽成 `publish` 并失败闭合。

| 专题 | 结论 |
|---|---|
|[85 检查点发布失败闭合复核](85-checkpoint-publish-fail-closed.md)|修前 `sync_dir` 失败仍返回成功 id（单测在旧代码上可复现）；句柄守卫挡目录内改名（err 32）但挡不住重开、`icacls /deny (WA)` 挡重开（err 5）；两条失败统一 `Checkpoint unavailable`、无残留、释放守卫后重试成功；Rust 135 单测 + 11 集成、Python 234、覆盖率 92.81%；真实掉电与非 NTFS 未测|

## Windows 检查点目录同步 · 0.3.39

基线 `bd26c1a`（`0.3.38`）。FS-01 第一批（`0.3.9`）同步了检查点数据本体，目录项同步只有 Unix；本批给 Windows 补上目录句柄刷新。

| 专题 | 结论 |
|---|---|
|[84 Windows 检查点目录同步复核](84-windows-checkpoint-dir-sync.md)|修前 Windows 分支为空实现，检查点目录项从未刷新；本机 NTFS 探测确认目录句柄可刷新；std `custom_flags` 实现、不加 FFI；Rust 133 单测 + 11 集成、Python 233、覆盖率 92.80%；真实掉电与非 NTFS 未测|

## MCP stdio 响应读取上限 · 0.3.38

基线 `bd7de2e`（`0.3.36`），在 `0.3.37` 之后。stdio 服务器的标准输出此前被无上限地按行读取；现在每个服务器进程一次运行最多读入 4 MiB，越界即按协议错误拒绝。

| 专题 | 结论 |
|---|---|
|[83 MCP stdio 响应读取上限复核](83-mcp-stdout-bound.md)|修前 6 MiB 的工具描述被整包接受（退出码 0）；修后退出码 3、1 秒内结束；上限加在 `spawn_stdio` 上覆盖三处调用点；Rust 132 单测 + 11 集成、Python 233、覆盖率 92.78%；上限以内的回复仍整包读入并解析|

## 代码页回退、控制台窗口与测试维护 · 0.3.37

基线 `bd7de2e`（`0.3.36`）。[78](78-batch-review.md) 第四节四轮的落地，加上测试套件自身的控制台窗口问题。

| 专题 | 结论 |
|---|---|
|[80 代码页回退策略定稿复核](80-code-page-fallback-policy.md)|三条修前样本（截断的 UTF-8 整段乱码、截断的 GBK 整段丢失、单字节代码页对 GBK 字节"成功"）；保留 `cmd.exe` 写出的控制台代码页并给单字节代码页的解码加说明行，而不是只留多字节代码页；非 936 系统未实测|
|[81 测试套件不再开控制台窗口复核](81-test-suite-console-window.md)|5 个取消用例每轮弹 5 个窗口的来源；改用无窗口的私有控制台并断言窗口数为 0；标准流需显式传递（实现期发现输出丢失）；会启动进程的 9 个脚本经共用模块在无控制台宿主下不再开窗，其中 4 个实测、5 个仅静态核对|
|[82 测试可维护性复核](82-test-maintainability.md)|侧车回收断言拆成独立用例（D3）；两个隔离单测改为带子进程输出的断言（D4）；[78](78-batch-review.md) 第四节四轮至此全部落地|

## 文档质量评估 · 0.3.30 快照

基线 `71ce845`（`0.3.30`）。只读评估 `README.md`、`README.en.md`、`docs/README.md` 与 `docs/` 下全部中文文档，给出加权评分（中文 7.75 B+ / 英文 6.55 C+）与 C1–C14、E1–E18 问题清单；P0/P1 结论已在 `0.3.34` 的文档轮落地（`19-source-guide` 降级 + `19b-module-map` 新增、英文侧补按键表 / 斜杠命令 / 本地编辑 / 工具参数 / Hooks / MCP）。本文件按记录约定保留当时的评估快照，其中的版本号、测试数与覆盖率对应 `0.3.30`。

| 专题 | 结论 |
|---|---|
|[79 文档质量评估](79-doc-quality-review.md)|中文 B+（7.75）/ 英文 C+（6.55）；高优先 3 条（`README.md` 数字速览表头倒置、`docs/19-source-guide.md` 全面过期、英文缺本地编辑命令）已在后续轮次处理；链接校验 1142 个本地链接 0 断链|

## 三轮集中审查 · 0.3.31–0.3.33

基线 `71ce845`（`0.3.30`）。`verify.py` + `coverage.py` 完整验证（Rust 133 + Python 227 = 360 测试、LLVM 行覆盖 92.58%、release `rcc 0.3.33` / 10.32 MB），按文件行号列出 16 条问题（2 阻断、4 中、10 低）并给出后续四轮（`0.3.34`–`0.3.37`）的具体做法。

| 专题 | 结论 |
|---|---|
|[78 三轮批次集中审查](78-batch-review.md)|阻断 D1/D2（README 与 `docs/README.md` 的版本 / 测试数 / 覆盖率口径过期）已在本批修正并同步中英文；中 4 条（英文代码页静默乱码、侧车回收缺链接预检、`read_dir` 失败静默、`denied` 判定重复）不影响已交付行为，按序排入后续四轮；四轮已于 `0.3.35`–`0.3.37` 全部落地，见 [80](80-code-page-fallback-policy.md)、[81](81-test-suite-console-window.md) 与 [82](82-test-maintainability.md)|

## 审计失败原因 · 0.3.33

基线 `71ce845`（`0.3.30`，本轮工作树基于 `0.3.32`）。PERM-03 第七批：结果审计记录在 `status=failed` 时多一个 `message`（`audit_clamp` 截 256 字符 + `…`），`ok` / `denied` / `declined` / `cancelled` / `invalid_stop` / `budget_exhausted` 不带该字段；拒绝判定提成 `denied(msg)`，`status`、`approval`、写失败告警、轮转与锁不变。

| 专题 | 结论 |
|---|---|
|[77 结果审计记录失败原因复核](77-audit-failure-message.md)|Windows 本地通过：Rust 122 单测（+1）+ 11 离线集成、Python `rules.py` 14 项（+1，未知技能 → `status=failed` + `message` 含 `Unknown skill`）；300 汉字截到 257 字符；实现期修出单测里 `crate::Shell` 应写作 `rcc::Shell`；拒绝原因、外部工具 stderr 与脱敏口径列为边界|

## 会话清理回收侧车 · 0.3.32

基线 `71ce845`（`0.3.30`，本轮工作树基于 `0.3.31`）。STORE-02 第七批：`prune_mode` 删掉 `<id>.jsonl` 后连带删 `<id>.lock`（持锁先试删、关句柄失败再删一次，均 best-effort），真实清理末尾回收"合法 id + 无日志 + `try_lock` 成功"的无主侧车；`--dry-run`、`/sessions`、`--resume` 不动文件；输出文案与返回三元组不变。

| 专题 | 结论 |
|---|---|
|[76 会话清理回收 `.lock` 侧车复核](76-prune-lock-reclaim.md)|Windows 本地通过：Rust 121 单测（+1）+ 11 离线集成、Python `session.py` 48 项；单测覆盖 `(3,3) → dry-run 不动 → prune 后 (1,1)`、无主侧车被回收、被持锁的同形侧车不删；实现期修出伪造 id 少一位与子进程失败无输出两个问题；解锁窗口、仅清理时回收、不计数列为边界|

## Shell 沙箱第四批 · 0.3.31

基线 `71ce845`（`0.3.30`）。SH-01 第四批：`shell.rs` 的 `Output::format` 不再一律 `from_utf8_lossy`——合法 UTF-8 走快路径，其余按控制台输出代码页 → `GetOEMCP` → `GetACP` 严格解码（`MB_ERR_INVALID_CHARS`），都失败才 lossy；`Output` 原始字节、截断计数与 Unix 路径不变。

| 专题 | 结论 |
|---|---|
|[75 Windows Shell 输出代码页解码复核](75-windows-output-codepage.md)|Windows 本地通过：Rust 120 单测（+2）+ 11 离线集成、Python `shell.py` 15 项（+1，GBK 字节端到端解出 `拒绝访问` 且无 `U+FFFD`）；实现期只修出"版本号先改导致 `--locked` 拒绝"；"控制台代码页本身为 936"的首选分支仅单测覆盖、子进程自行 `chcp` 与同流混编列为边界|

## 文档轮 2 · 0.3.30

基线 `e0ad340`。纯文档轮：README 中英文提升——测试数字、沙箱名、Hooks 截断标记、MCP stderr、`Read` Deny 传播、审计字段、`prune --dry-run`、目录锚点、导航、架构图，以及英文 README 的环境变量 / 退出码 / 已知边界；同时把「macOS job 因 runner 容量被取消」的判读写进 [67](../67-github-actions-matrix.md)。不改源码与版本号。

| 专题 | 结论 |
|---|---|
|[74 文档轮 2 复核](74-readme-round.md)|15 项改前发现全部修正；`README` + `docs` 全量本地链接 0 断链；新增命令示例用 release 实跑验证；run `53004100764` / `53062650117` 的 macOS job 是 runner 未分配被取消（无步骤执行），不是测试失败|

## Shell 沙箱第三批 · 0.3.30

基线 `676d4a2`（`0.3.29`）。SH-01 第三批：Linux 的 Landlock 沙箱里 `/tmp` 不可写，沙箱命令的 `TMPDIR` / `TMP` / `TEMP` 指到 `<root>/.rcc-sandbox-tmp`（每问题创建、结束移除、残留复用）；守卫升为平台无关的 `sandbox::Guard`，Windows 行为不变。

| 专题 | 结论 |
|---|---|
|[73 Shell 沙箱第三批复核](73-linux-sandbox-tmpdir.md)|Windows 本地回归通过（17 项沙箱 / Shell / Guard 单测、4 项端到端）；Linux 本机 Docker 容器实测 `mktemp` 被拒、`$TMPDIR` 可写、`Guard` 生命周期通过，逐工具失败程度未实测；实现期修出 `Guard.label` 的 `dead_code` 与未使用导入；Rust 129 + Python 225 = 354、覆盖率 9212/9959 = 92.50%、release 10,752,000 字节；SH-01 仍剩网络 / 读隔离 / seccomp / macOS 等|

## Shell 沙箱第二批 · 0.3.29

基线 `52cfc62`（`0.3.28`）。SH-01 第二批：Windows 的 `--sandbox` 命令改以 Low 完整性运行（`CreateRestrictedToken` + `CreateProcessAsUserW`，非提权），root 外写入被内核拒绝；root 标签每问题降一次、结束原样还原；`TEMP`/`TMP` 指进 root；Linux / macOS 不变。

| 专题 | 结论 |
|---|---|
|[72 Shell 沙箱第二批复核](72-low-integrity-sandbox.md)|Windows 本地验证通过（Low 下 root 内写成功、root 外写 `PermissionError`、`%TEMP%` 落在 root 内、会话退出后标签恢复且临时目录移除、`icacls` 预打标签原样恢复）；实现期修出 verbatim 工作目录让 `cmd` 退回 `C:\Windows`、非规范完整性 SID、属性列表 FFI 签名、空 SACL 读回四类问题；Rust 128 + Python 225 = 353、覆盖率 9200/9948 = 92.48%、release 10,829,824 字节；SH-01 仍剩网络 / 读隔离 / Linux seccomp / macOS 等|

## Shell 沙箱第一批 · 0.3.28

基线 `bbb4d72b`（`0.3.27`）。SH-01 第一批：新增 opt-in `--sandbox`（仅搭配 `--allow-shell`），Windows Job Object（512 MiB/32 进程/kill-on-close、`CREATE_SUSPENDED` + `NtResumeProcess`），Linux Landlock 写隔离（root 外写入拒绝），macOS 及其他平台拒绝；未启用时默认 Shell 行为不变。

| 专题 | 结论 |
|---|---|
|[71 Shell 沙箱第一批复核](71-shell-sandbox.md)|Windows 本地验证通过（Job 内存 640 MiB 触发 MemoryError、超时清理进程树、预览/结果 `sandbox: job-object`）；Linux Landlock 写阻止与 macOS 拒绝由 GitHub Actions 验证；Rust 121 + Python 224 = 345、覆盖率 8598/9301 = 92.44%、release 10,706,944 字节；SH-01 仍剩 AppContainer/网络/读隔离/macOS 等|

## REL-01 真实模型验收重跑 · 0.3.27

基线 `7ebbb9e9`（`0.3.26`）。REL-01 真实模型验收：用第三方中转（One-API 兼容）端点凭据对当前 release 二进制运行 `scripts/accept_real.py` 全量 `R1`–`R11`，`R9`/`R10`/`R11` 首次真实通过；产品源码零改动，仅版本号 `0.3.26` → `0.3.27` 与文档同步。

| 专题 | 结论 |
|---|---|
|[70 REL-01 真实模型验收重跑复核](70-real-acceptance-rerun.md)|`accept_real.py` **11/11 passed**（R1–R11；R9 `summary_ready=true mode=compact+model`、R10 `summary_merged=true mode=compact+model`、R11 `summary_refreshed=true summary_used=true`）；本地 Rust 119 + Python 220 = 339、覆盖率 8424/9102 = 92.55%、release 10,777,600 字节；Anthropic 协议验收受外部条件阻塞（HTTP 429/403）与 Gitee CI 未核对列为边界|

## GitHub Actions 跨平台验证基座 · 0.3.26

基线 `035284c4`（`0.3.25`）。REL-01 跨平台验证：新增 `.github/workflows/ci.yml` 在 `ubuntu-latest` / `macos-latest` 运行 `scripts/verify.py`，Ubuntu 额外运行 `coverage.py`；修复首次 CI 暴露的 11 个 Unix `ValueError: flush of closed file`（`tests/network.py::close_stdin`），无产品代码改动。

| 专题 | 结论 |
|---|---|
|[69 GitHub Actions 跨平台验证基座复核](69-github-actions-matrix.md)|CI run `52941123764`（`0e1b3950`）Ubuntu/macOS 均 success（220 tests，1 个 Windows 专属跳过；Ubuntu 覆盖率 8417/9095 = 92.55%）；本地 Windows Rust 119 + Python 220 = 339、覆盖率 8424/9102 = 92.55%、release 10,777,600 字节；CI 不跑真实模型/PTY/soak/打包/变异，Gitee CI 仍未核对列为边界|

## Read deny 过滤搜索 · 0.3.25

基线 `63c0818e`（`0.3.24` + 开源整理）。PERM-03 第六批：`Policy::path_allowed` 在 `Glob`/`Grep` 过滤时额外检查 `Read` 的 `Deny` 规则，命中候选路径即隐藏；仅传播 Deny，`Read` 的 Allow 不充当搜索白名单；`Glob`/`Grep` 自身规则与 `Read` 决策不变。

| 专题 | 结论 |
|---|---|
|[68 Read deny 自动过滤 Glob/Grep 复核](68-read-deny-filter-search.md)|Rust 119（108 单测 + 11 离线集成）+ Python 220（rules 13）= 339 测试通过（Debug/Release），LLVM 行覆盖 92.55%（8424/9102）；新增测试验证 Read deny 隐藏 `secret/**` 且 Read allow 不缩窄搜索、`other.txt` 仍出现；无新依赖；行为收紧、Edit/Write deny 不传播、Shell 不受限列为边界|

## Hook payload 截断标记 · 0.3.24

基线 `d648beba`（`0.3.23`）。HOOK-02 第三批：`clamp` 在超限时追加 `…[truncated]`（12 字符），保留前 `max_chars - 12` 字符，总字符数仍为 env 1024 / stdin 3800；未超限或恰好等于上限不加标记；JSON 结构、16 KiB 字节上限与 hook 协议不变。

| 专题 | 结论 |
|---|---|
|[67 Hook payload 截断标记复核](67-hooks-truncation-marker.md)|Rust 119（108 单测 + 11 离线集成）+ Python 219 = 338 测试通过（Debug/Release），LLVM 行覆盖 92.56%（8418/9095）；Rust 单测断言 env 1024 带后缀、stdin 2000 字符完整、5000 emoji stdin ≤3800 带后缀且 ≤16 KiB；无新依赖；截断保留内容少 12 字符、NUL 过滤语义差异与后缀可被仿冒列为边界|

## MCP stderr 超时/取消 · 0.3.23

基线 `8f18858a`（`0.3.22`）。MCP-02 第三批：`MCP stderr:` 诊断输出条件扩展 `Timeout`/`Cancelled`——list/perform 接受 `Error::{Protocol,Timeout,Cancelled}`，call 接受 `CallFailure::{Failed,Timeout,Cancelled}`；`Declined`/成功/用法错误仍不打印；捕获（前 1 KiB + 后 1 KiB）与 ≤512 字符净化、错误语义不变。

| 专题 | 结论 |
|---|---|
|[66 MCP stderr 超时/取消诊断复核](66-mcp-stderr-timeout.md)|Rust 119（108 单测 + 11 离线集成）+ Python 219 = 338 测试通过（Debug/Release），LLVM 行覆盖 92.55%（8409/9086）；超时测试改用 `noisy_slow` 并断言 `MCP stderr:`/`noisy warning` 出现，保留超时文本与 `cancel:` 通知断言；`fail_stdio`/`noisy`/`decline` 等既有测试回归通过；无新依赖；用户取消可能多一行诊断、取消分支未单独加用例、Unix/macOS 未实测列为边界|

## MCP stderr 前尾保留 · 0.3.22

基线 `c932bb3b`（`0.3.21`）。MCP-02 第二批：stdio stderr 捕获由“仅 2 KiB 尾部”改为前 1 KiB + 后 1 KiB；输出截断时保留前 256 + ` ... ` + 后 253 字符（总长 ≤512）；触发条件仍仅 `Error::Protocol`/`CallFailure::Failed`，超时/取消仍不输出。

| 专题 | 结论 |
|---|---|
|[65 MCP stderr 前尾保留复核](65-mcp-stderr-head-tail.md)|Rust 119（108 单测 + 11 离线集成）+ Python 219 = 338 测试通过（Debug/Release），LLVM 行覆盖 92.55%（8406/9083）；`fail_stdio` 脚本增加 `server-head-marker`，测试断言前尾 marker 与 `...` 出现、600 连 `x` 不出现、`noisy` 正常路径不输出；无新依赖；字节截断可能切开 UTF-8、输出布局变化与 `Timeout`/`Cancelled` 仍静默列为边界|

## 审批方式细分 · 0.3.21

基线 `f0ac11ab`（`0.3.20`）。PERM-03 第五批：结果审计记录新增 `approval` 字段（`auto` / `confirm` / `none`）。`Registry.pending_approval` 按 `(Kind,target)` FIFO 记录 precheck 通过后的方式，`finish` 消费；`auto` 不细分 base 与规则 allow，`confirm` 是否批准看 `status`。

| 专题 | 结论 |
|---|---|
|[64 审计结果记录审批方式细分复核](64-approval-audit.md)|Rust 119（108 单测 + 11 离线集成）+ Python 219（rules 12）= 338 测试通过（Debug/Release），LLVM 行覆盖 92.54%（8372/9047）；既有审计回环断言 denied=`none` / ok=`auto`，新增 Shell `ask` 非 TTY EOF 拒绝测试断言 `decision=ask`/`status=declined`/`approval=confirm`；无新依赖；`auto` 不细分来源、`confirm` 不代表批准、无 precheck 路径为 `none` 列为边界|

## 审计轮转/锁 · 0.3.20

基线 `50ef1897`（`0.3.19`）。PERM-03 第四批：审计追加对 `<FILE>.lock` 独占加锁；`RCC_AUDIT_ROTATE_BYTES`（`1024..=1073741824`，`0`/缺省关闭）开启时追加前按大小把 `<FILE>` 轮转到 `<FILE>.1`（单备份）；预检写失败仍 fail-closed，结果写失败仅告警。

| 专题 | 结论 |
|---|---|
|[63 审计文件跨进程锁与按大小轮转复核](63-audit-rotation.md)|Rust 119（108 单测 + 11 离线集成）+ Python 218（rules 11）= 337 测试通过（Debug/Release），LLVM 行覆盖 92.54%（8348/9021）；新增轮转测试验证 1080 字节旧文件 + 阈值 1024 完整入 `.1`、新文件两行记录、`.lock` 存在，以及非法阈值 10 联网前退出 2 零请求；无新依赖；单行超阈值直接写入、单备份、锁阻塞无超时、未做多进程争用压力测试列为边界|

## 交互清理 dry-run · 0.3.19

基线 `a5775914`（`0.3.18`）。STORE-02 第六批：交互 `/sessions prune KEEP --dry-run` 预览。复用 `session::prune_dry_run(k, protect)` 与当前会话保护，输出 `Would remove N sessions (kept K, skipped S busy)`，不删除 `.jsonl`；Usage 为 `Usage: /sessions prune KEEP (0..=100000) [--dry-run]`（保留旧前缀）；默认真实删除不变。

| 专题 | 结论 |
|---|---|
|[62 交互 `/sessions prune --dry-run` 复核](62-interactive-prune-dry-run.md)|Rust 119（108 单测 + 11 离线集成）+ Python 217（session 48）= 336 测试通过（Debug/Release），LLVM 行覆盖 92.58%（8309/8975）；新增交互 dry-run 测试覆盖 3 会话预览不删文件、非法 `--dry-run` 位置走 Usage、当前会话保护下 `prune 0 --dry-run` 计 3 留 1、真实清理删 3 剩 1；无新依赖；预览快照与 `try_lock` 触碰锁文件列为边界|

## 清理 dry-run · 0.3.18

基线 `d4351059`（`0.3.17`）。STORE-02 第五批：`rcc sessions prune KEEP --dry-run` 预览旧会话清理。`session::prune_dry_run` 与 `prune` 共用 `prune_mode(keep, current, dry_run)`，同样 `try_lock` 跳过忙碌会话，只输出 `Would remove N sessions (kept K, skipped S busy)`，不删除 `.jsonl`；交互 `/sessions prune` 与默认真实删除不变。

| 专题 | 结论 |
|---|---|
|[61 `sessions prune --dry-run` 复核](61-sessions-prune-dry-run.md)|Rust 119（108 单测 + 11 离线集成）+ Python 216 = 335 测试通过（Debug/Release），LLVM 行覆盖 92.57%（8302/8968）；新增 Python dry-run 测试覆盖不删文件、忙碌跳过同口径、释放后清理与非法 flag；无新依赖、无权限面变化；预览为当时快照、dry-run 仍触碰锁文件列为边界|

## 规则命中来源审计 · 0.3.17

基线 `b79e6b06`（`0.3.16`）。PERM-03 第三批：`TargetRule` 增加 `RuleSource`（`cli`/`project`/`user`），`Policy::explain_call` 返回决策与命中的最高优先级规则；`--rules-audit` 预检记录新增 `rule_source`（规则来源 / `base` / `repeated_denial`）与 `rule_match`（pattern 或 `null`）；决策行为与结果审计不变。

| 专题 | 结论 |
|---|---|
|[60 规则命中来源审计复核](60-rule-source-audit.md)|Rust 119（108 单测 + 11 离线集成）+ Python 215 = 334 测试通过（Debug/Release），LLVM 行覆盖 92.56%（8288/8954）；`RuleSource` 三类加载来源与 CLI 命中/base 未命中审计字段断言通过；无新依赖、无格式变更；只记最高优先级一条（同优先级 user→cli→project 先出现者）、Glob/Grep 逐文件过滤仍为 base 列为边界|

## `/export` 流式写出 · 0.3.16

基线 `1dcd447b`（`0.3.15`）。STORE-02 第四批：`session::export` 从整串内存拼接改为 `BufWriter<&mut File>` 逐段 `write!`（头部 + 每对 Question/Answer），`flush`/`drop`/`sync_all`；失败仍删除新建文件并返回 `Export failed`。Markdown 字节、`create_new` 防覆盖/链接、路径校验与 `--no-save` 行为不变。

| 专题 | 结论 |
|---|---|
|[59 `/export` 流式写出复核](59-export-streaming.md)|Rust 119（108 单测 + 11 离线集成）+ Python 215（session 46）= 334 测试通过，LLVM 行覆盖 92.59%（8254/8915）；既有 Rust 导出单测与 Python 导出回环（含空格路径、两对问答、重复路径原文件不变、空路径/缺失父目录、`--no-save`）全部通过，证明输出字节与错误语义一致；无新依赖、无格式变更；不可回导 Markdown、错误细分与性能基准列为非阻塞观察|

## 工具审批/执行结果审计 · 0.3.15

基线 `35c747ea`（`0.3.14`）。PERM-03 第二批：`--rules-audit` 预检记录增加 `phase:"precheck"`；`Registry::finish` 为每次工具调用追加 `phase:"result"` 记录（`time_ms/tool/截断 target/status`），status 按 Outcome 映射 `ok/denied/declined/failed/cancelled/invalid_stop/budget_exhausted`；结果写入失败仅 stderr 告警 `Permission audit result failed`，不改变工具结果；不记参数/正文。

| 专题 | 结论 |
|---|---|
|[58 工具审批/执行结果审计复核](58-permission-result-audit.md)|Rust 119（108 单测 + 11 离线集成）+ Python 215（rules 10）= 334 测试通过，LLVM 行覆盖 92.60%（8252/8911）；审计回环断言 4 条记录 precheck(secret deny)→result(secret denied)→precheck(ok allow)→result(ok ok) 且 result 无 content；审计非法路径/重复 flag 与预检写失败闭合回归通过；审批方式细分、failed 原因、日志轮转/顺序列为非阻塞观察|

## 用户规则禁用开关 · 0.3.14

基线 `c895adba`（`0.3.13`）。PERM-03 第一批：`Rules::load_user()` 读取 `RCC_NO_USER_RULES`：未设置/`0` 保持原行为，`1` 直接返回空规则（不访问/不校验 `~/.rcc/rules.json`），其它值返回 `RCC_NO_USER_RULES must be 0 or 1`（联网前退出码 2）；`USAGE` 同步说明。只影响用户级规则，不改 `--rules`/`--trust-rules` 合并与 `load_user_from`。

| 专题 | 结论 |
|---|---|
|[57 用户规则禁用开关复核](57-user-rules-disable.md)|Rust 119（108 单测 + 11 离线集成）+ Python 215（+1，rules 10）= 334 测试通过，LLVM 行覆盖 92.63%（8216/8870）；`RCC_NO_USER_RULES=1` 时用户 deny 不拦截 Read、非法用户 JSON 仍正常请求、非法值 `2` 退出码 2 且零请求均有断言；既有用户/项目规则与审计测试回归通过；显式 opt-out 安全语义与子进程继承列为非阻塞观察|

## 会话清理 CLI · 0.3.13

基线 `3b9f555c`（`0.3.12`）。STORE-02 第三批：`repl::start` 开头把 `sessions` 参数分派扩展为 `rcc sessions`（列表）与 `rcc sessions prune KEEP`（0..=100000；调用 `session::prune(keep, None)` 并打印 `Removed N sessions (kept K, skipped S busy)`）；`USAGE` 同步说明。其他 `sessions` 参数返回 `USAGE` 退出码 2。复用既有清理规则/锁保护，不改交互 `/sessions prune`。

| 专题 | 结论 |
|---|---|
|[56 命令行 `sessions prune` 复核](56-sessions-prune-cli.md)|Rust 119（108 单测 + 11 离线集成）+ Python 214（+1，session 46）= 333 测试通过，LLVM 行覆盖 92.62%（8209/8863）；创建 3 会话后 `rcc sessions prune 1` 输出 `Removed 2 sessions (kept 1, skipped 0 busy)` 且只剩最新 `new-c`、`rcc sessions` 只列最新、缺参/非数字/100001 退出码 2 且日志数仍 1；既有 REPL prune/导出/保存恢复测试回归通过；无 dry-run、CLI 无当前会话保护、`.lock` 残留与部分失败不回滚列为非阻塞观察|

## MCP stdio stderr 有界采集 · 0.3.12

基线 `41a8b3e`（`0.3.11`）。MCP-02 第一批：`spawn_stdio` 把子进程 stderr 从 `Stdio::null()` 改为 `Stdio::piped()`，后台任务持续异步 drain 并用 `VecDeque<u8>` 保留最多 2 KiB 尾部；子进程收尾后最多等 300 ms 收集（超时 abort）。仅 `Error::Protocol`（`list_stdio`/`perform_stdio`）与 `CallFailure::Failed`（`call_stdio`）且 stderr 非空时，向 stderr 输出净化后的 `MCP stderr: <摘要>`（UTF-8 lossy、控制/空白折叠、尾部 ≤512 字符）；成功/超时/取消/拒绝路径不输出，退出码/错误枚举/工具语义不变。

| 专题 | 结论 |
|---|---|
|[55 MCP stdio stderr 有界采集复核](55-mcp-stderr-capture.md)|Rust 119（108 单测 + 11 离线集成）+ Python 213（+1，mcp_stdio 10）= 332 测试通过，LLVM 行覆盖 92.62%（8196/8849）；`fail_stdio` 写 5000 个 x + 尾标后退出，`status` 退出码 3、stderr 含 `MCP stderr:` 与尾标且不含 `x*600`；`noisy` 正常 `list` stdout 含 `demo.echo` 且 stderr 不含 `MCP stderr`/warning；既有 9 项 mcp_stdio 测试全部回归通过；尾缓冲覆盖、300 ms 收集超时与敏感信息列为非阻塞观察|

## 会话清理 · 0.3.11

基线 `2b348f3`（`0.3.10`）。STORE-02 第二批：新增 `/sessions prune KEEP`（0..=100000），对 `session::list()` 返回的当前目录有效会话按最近优先保留 KEEP 个，当前会话始终保护；待删会话先 `Log::lock`（`try_lock`），拿到锁才删除 `{id}.jsonl`，锁忙跳过并计入 `skipped busy`；不删 `.lock`、检查点、其它目录或损坏会话。输出 `Removed N sessions (kept K, skipped S busy)`。

| 专题 | 结论 |
|---|---|
|[54 会话清理复核](54-session-prune.md)|Rust 119（108 单测 + 11 离线集成）+ Python 212（+2，session 45）= 331 测试通过，LLVM 行覆盖 92.58%（8127/8778）；用法校验、三会话 `/sessions prune 1` 只剩最新 `newest`、`KEEP=0` 保护当前 `current-one`、锁忙 `Removed 0 sessions (kept 2, skipped 1 busy)` 且解锁后删除旧会话均有断言；既有会话列表/导出/保存重试测试回归通过；不可恢复删除、`.lock` 残留、无自动清理列为非阻塞观察；全量首跑既有 shell 超时两项受负载抖动失败，单独重跑与完整重试均通过并已记录|

## 会话导出 · 0.3.10

基线 `bd89078`（`0.3.9`）。STORE-02 第一批：新增显式 `/export PATH`，把当前内存问答写成固定 Markdown（`# rcc session export`、`Session: <id>`、`Pairs: <n>`、`## Question N` / `### Answer N`）；`session::export` 用 `create_new` 只建新文件（已存在含链接返回 `Export destination already exists`），拒绝空/控制字符路径（`Invalid export path`），不自动建父目录，写/同步失败删除新建文件并返回 `Export failed`；不修改 JSONL、`persisted`、`save_failed`，`--no-save` 与降级会话可导出。命令计数 16 → 17。

| 专题 | 结论 |
|---|---|
|[53 会话导出复核](53-session-export.md)|Rust 119（108 单测 + 11 离线集成）+ Python 210（+2，session 43）= 329 测试通过，LLVM 行覆盖 92.59%（8098/8746）；导出成功含空格路径/固定 Markdown/日志 id、重复路径 `Export destination already exists` 且原文件不变、空路径 `Usage: /export PATH`、缺失父目录 `Export failed` 且不建目录、`--no-save` 输出 `(new)` 且不建 `sessions` 均有断言；既有存储/摘要/恢复测试回归通过；不可回导格式、错误细分与流式写出列为非阻塞观察|

## 状态目录检查点原子发布 · 0.3.9

基线 `8ac4f99`（`0.3.8`）。FS-01 第一批：`Plan::save` 先在 `commit.lock` 内写 `.rcc-stage-<16位随机>` staging 并 `sync_all`，再 `persist_noclobber` 到最终 `rcc-<16位>`；`restore` 仍只接受合法 `rcc-` id；Unix 下同步检查点目录项。每次保存前清理遗留 `.rcc-stage-*` 普通非链接文件，合法检查点不清理。检查点格式、`commit.lock` 协议与编辑/恢复流程不变。

| 专题 | 结论 |
|---|---|
|[52 状态目录检查点原子发布复核](52-state-checkpoint-durability.md)|Rust 118（107 单测 + 11 离线集成）+ Python 208（+3，edit 32）= 326 测试通过，LLVM 行覆盖 92.57%（8031/8676）；强杀持锁子进程后锁释放并提交成功、只读目标拒绝且无检查点、遗留 `.rcc-stage-stale` 在下次提交清理且合法检查点保留均有断言；既有检查点/恢复/提交锁测试回归通过；真实断电与外部非协作写入仍列 FS-01 残留|

## 模型摘要刷新与可见性 · 0.3.8

基线 `cfae0e3`（`0.3.7`）。`/compact model refresh` 显式丢弃旧摘要并按当前旧前缀重新生成（`fresh_summary` 复用首次摘要 prompt 与预算，不带 `Previous summary`、无工具）；无旧 pair 不调用；失败（HTTP/超时/无 key/空或无效响应/协议错/prompt 放不下）时若已有摘要保留旧摘要，否则回退本地模板；`/context` 在摘要存在时追加 `summary_pairs/summary_tokens/summary_used`，由 `Selection.model`/`Stats.summary` 同源给出本次是否实际选中模型摘要；默认 `/context` 与 `/compact model` 行为不变；`accept_real.py` 新增 R11（未实跑）。

| 专题 | 结论 |
|---|---|
|[51 模型摘要刷新复核](51-model-summary-refresh.md)|Rust 118（107 单测 + 11 离线集成）+ Python 205（+2 = session 41）= 323 测试通过，LLVM 行覆盖 92.59%（8007/8648）；`refresh` 成功替换下一请求生效、HTTP 500 保留旧摘要、无旧 pair/无 key 不请求、`/context` 摘要字段与默认输出兼容、`Selection.model`/`Stats.summary` 均有断言；默认路径与 `0.3.7` 全部回归通过；真实模型未重跑（凭据不入库），刷新为“重做”语义、失败保留旧摘要与 `summary_tokens` 本地估算列为非阻塞观察|

## 模型摘要增量合并 · 0.3.7

基线 `010b3ef`（`0.3.6`）。`/compact model` 已有摘要且 `old_count > upto` 时做增量合并：`Previous summary:` 带上一份摘要正文（最多 `min(1024, budget/3)` token），`Newer conversation to merge:` 只带 `pairs[upto..old_count]` 新增旧 pair，合并为七字段新摘要并推进 `upto`；无新 pair 时不调用模型并提示已覆盖；合并失败保留旧摘要；首次生成/失败回退本地模板、用量待记和 OpenAI/Anthropic 路径保持；`Provider::summarize` 改为接收 prompt；`accept_real.py` 新增 R10（未实跑）。

| 专题 | 结论 |
|---|---|
|[50 模型摘要增量合并复核](50-model-summary-merge.md)|Rust 118（107 单测 + 11 离线集成）+ Python 203 = 321 测试通过，LLVM 行覆盖 92.62%；合并 prompt 预算/上一摘要截断/newer 省略单测、首次/合并成功与 HTTP 500 保留旧摘要/无新 pair 不调用回环均有断言；默认路径与 `0.3.6` 全部回归通过；真实模型未重跑（凭据不入库），真实长会话保真度与强制刷新入口列为非阻塞观察|

## 级联压缩 · 0.3.6

基线 `47cc6f7`（`0.3.5`）。`context::fit` 旧工具输出截短保持原行为；本地模板在第一条 `Q` 完整时省略重复 `Objective`、长 `Q` 截断仍保留短 `Objective`；新增显式 `/compact model`：一次无工具模型摘要（OpenAI/Anthropic 共用 `Provider::roundtrip`、输入/输出有界），缓存于 REPL `Scope`，摘要用量并入下一 Pair，失败/无 key/超时/空响应/Ctrl+C 回退本地模板；`/context` 摘要生效时显示 `mode=compact+model`；`accept_real.py` 新增 R9（凭据不入库，未实跑）。

| 专题 | 结论 |
|---|---|
|[49 级联压缩复核](49-cascade-compaction.md)|Rust 117（106 单测 + 11 离线集成）+ Python 201 = 318 测试通过，LLVM 行覆盖 92.62%；三级级联各级单测、`/compact model` OpenAI/Anthropic 回环、HTTP 500 回退本地、无 key 零请求均有断言；默认 `/compact` / overflow / 小预算 / 恢复保持通过；真实模型未重跑（凭据不入库），摘要质量、增量合并与级别 1 既有优先级列为非阻塞观察|

## 搜索并行化 · 0.3.5

基线 `170ca55`（`0.3.4`）。`files::project_until` 改为 `ignore::WalkBuilder::build_parallel()` + 自定义 `filter_entry`/visitor；保留分层 `.gitignore` 安全校验与白名单规则栈、预算/深度/遍历项上限、UTF-8/UTF-16 解码；`Files` 按 key 排序，取消映射 `WalkState::Quit`，`seen`/`bytes`/`count` 改原子；`search.rs` 的 200/100/200/32000 与 `files::LIMIT` 提常量并纳入工具描述守卫。

| 专题 | 结论 |
|---|---|
|[48 搜索并行化复核](48-search-parallel.md)|Rust 110（99 单测 + 11 离线集成）+ Python 198 = 308 测试通过，LLVM 行覆盖 92.46%；三组同 corpus 直调扫描 4.44× / 4.13× / 4.55×，五条 CLI 命令与 `0.3.4` 逐字节一致；取消、`.gitignore` 规则栈、64 层深度与常量守卫均有断言；CLI 墙钟受约 40 ms 启动开销稀释、线程上限 8 为实测选择列为非阻塞观察；真实模型未重跑（凭据不入库）|

## Skills 模型可发现 · 0.3.4

基线 `7722c8a`（`0.3.3`）。普通聊天/只读/MCP/子代理父模式系统提示注入技能名字 + 描述索引（未信任项目目录不出现）；新增只读 `Skill` 工具按名按调用展开正文（不预注入，结果 ≤32 KiB，索引 ≤4 KiB，受上下文预算截短）；`/skills`/`/skill` 行为不变；编辑/Shell 下模型技能关闭，子代理不开放 `Skill`。

| 专题 | 结论 |
|---|---|
|[47 Skills 模型可发现复核](47-skills-discoverable.md)|Rust 106（95 单测 + 11 离线集成）+ Python 198 = 304 测试通过，LLVM 行覆盖 92.60%；索引不预注入正文、未信任目录隔离、歧义/未知/非法正文、32 KiB 结果与 1024 窗口截断、OpenAI/Anthropic 回环、编辑/Shell 关闭与子代理不开放均有断言；真实模型未重跑（凭据不入库）|

## RCC.md 默认注入 · 0.3.3

基线 `b3a84ac`（`0.3.2`）。`--root DIR` 下根目录 `RCC.md` 自动作为项目偏好发送；`RCC_NO_RCC=1` 关闭；`/doctor` 显示来源与大小；解除与 `--allow-edit` 的互斥；拒绝链接/重解析点、非 UTF-8、NUL、空文件与 >16 KiB；系统提示继续声明项目文本不授予权限；`--root` 单独使用语义变更为合法空工具聊天。

| 专题 | 结论 |
|---|---|
|[46 RCC.md 默认注入复核](46-rcc-md-default.md)|Rust 100（89 单测 + 11 离线集成）+ Python 193 = 293 测试通过，LLVM 行覆盖 92.46%；自动加载 / 关闭 / 拒绝 / `--allow-edit` 组合 / `/doctor` 来源与大小 / 日志不外泄均有回环断言；真实模型未重跑（凭据不入库）；直接文件 symlink 等列为非阻塞观察|

## 工具描述能力化 · 0.3.2

基线 `29ea5d2`（`0.3.1`）。七条工具 `description` 从约束导向改为“能力 / 何时用 / 怎么组合 / 注意事项”，所有参数带 `description`；逻辑、依赖与参数结构零改动；描述长度 / 短语 / 数字常量守卫与“应用后必须重新 `Read`”新测试；真实模型提交前重跑 8/8。

| 专题 | 结论 |
|---|---|
|[45 工具描述能力化复核](45-tool-descriptions.md)|Rust 99（88 单测 + 11 离线集成）+ Python 193 = 292 测试通过，LLVM 行覆盖 92.49%；七条文案逐条对照代码（一条核实后否决）；上限 / 短语 / 数字跟随常量守卫；“应用后必须重新 `Read`”新测试；每请求增量不到默认预算 1%；提交前真实模型 8/8，R4 严格格式与基线一致|

## 压缩摘录保真 · 0.3.1

基线 `bf3b23f`（`0.3.0`）。`/compact` 的 Details 段用户原话优先逐字（固定上限 256 估算 token）；极小预算放不下时回退旧 `cap` 摘录且不宣称逐字；答案仍截断；`Objective`/`Active` 不变。

| 专题 | 结论 |
|---|---|
|[44 压缩摘录保真复核](44-compact-user-words.md)|Rust 97（86 单测 + 11 离线集成）+ Python 192 = 289 测试通过，LLVM 行覆盖 92.41%；`Q` 优先逐字、`A` 仍截断、超长粘贴有界；极小预算回退旧 `cap`；`Objective` 冗余转 L12|

## 会话保存重试 · 0.2.18

基线 `e467496`（`0.2.17`）。`chat` 新增 `/save`：对 `0.2.13` 降级后的内存会话做一次人发起的重试落盘；续写失败时改为保留 `Log`（id / 锁 / 已落盘字节）而非置空，`Session.persisted` 游标保证首次创建失败写全部、续写失败只追加未落盘部分；成功恢复常规落盘，失败保持降级且不计入退出码。

| 专题 | 结论 |
|---|---|
|[43 会话保存重试复核](43-session-save-retry.md)|Rust 93（82 单测 + 11 离线集成）+ Python 191 = 284 测试通过，LLVM 行覆盖 92.32%；`/save` 全部可达分支覆盖；STORE-02“降级后无重试命令”收敛|

## Hooks 链总时长预算 · 0.2.17

基线 `1b152be`（`0.2.16`）。`.rcc/hooks.json` 顶层可选 `total_timeout_ms`（100..300000）封顶单次 Pre/Post/Stop hook 链；每个 hook 超时取 `min(单 hook timeout, 剩余预算)`；耗尽返回 `hook chain total timeout exceeded`；Pre/Stop fail-closed，Post 只告警一条并停止该 tool 后续 Post hook；不跨同批多调用或跨事件共享。

| 专题 | 结论 |
|---|---|
|[42 Hooks 链总时长预算复核](42-hook-total-timeout.md)|Rust 92（81 单测 + 11 离线集成）+ Python 188 = 280 测试通过，LLVM 行覆盖 92.07%；单链预算与失败闭合收敛|

## 子代理 token 计入父用量 · 0.2.16

基线 `4d578ef`（`0.2.15`）。子代理内部模型请求的 `tokens`/`missing` 通过 `Usage::merge` 汇入父轮次 `/usage` 与持久化 Pair；`merge` 饱和累加且不覆盖父 `last`；`ask` 用 `RefCell` 顺序借用，`try_run` 结束无论成功/失败/取消均合并一次。

| 专题 | 结论 |
|---|---|
|[41 子代理 token 计入父用量复核](41-subagent-usage.md)|Rust 88（77 单测 + 11 离线集成）+ Python 187 = 275 测试通过，LLVM 行覆盖 91.92%；SUBAGENT-01 成本计数缺口收敛|

## PreToolUse 输入改写 · 0.2.15

基线 `0e2fc37`（`0.2.14`）。`PreToolUse` allow 输出支持 `updated_input`（同工具参数对象；Mcp 为 arguments）；多 hook last-wins；改写后用 `tools::parse` 重新解析并进入权限/审计/审批；非法改写整批阻断 `invalid updated_input`；`PostToolUse`/`Stop` 忽略；模型历史保留原参数。

| 专题 | 结论 |
|---|---|
|[40 PreToolUse 输入改写复核](40-hook-input-rewrite.md)|同工具改写、重新授权/审计、非法失败闭合与 last-wins；Rust 87 + Python 186 = 273 测试通过，LLVM 行覆盖 91.86%；HOOK-02 剩余异步/总预算/更多事件|

## 权限审计日志 · 0.2.14

基线 `bf9b399`（`0.2.13`）。新增显式 `--rules-audit FILE`：`Registry::precheck` 每次追加一行 JSONL（`time_ms/tool/target/base/decision/repeated_denial`），目标前 256 字符（Mcp 仅工具名）；启动校验链接/非普通文件与可写性；运行时写失败使调用失败闭合；子代理不继承审计。

| 专题 | 结论 |
|---|---|
|[39 权限审计日志复核](39-rules-audit.md)|决策 JSONL、目标截断、路径校验与写失败闭合；Rust 86 + Python 184 = 270 测试通过，LLVM 行覆盖 91.83%；PERM-03 剩余隐式发现/allow-always/事件级审计|

## 会话保存降级 · 0.2.13

基线 `1aa8b54`（`0.2.12`）。存储类失败（`Session storage unavailable`/`Session cannot be opened`）时 `Session::remember_with_meta` 打印一次警告并降级为内存会话继续交互；外改/锁冲突等完整性错误仍返回错误（退出码 2）；降级后不再新建日志文件，按内存上限计量。

| 专题 | 结论 |
|---|---|
|[38 会话保存失败交互降级复核](38-session-save-fallback.md)|仅存储失败降级、完整性错误保持失败闭合、降级后不新建会话与内存上下文保留；Rust 85 + Python 183 = 268 测试通过，LLVM 行覆盖 91.84%|

## 用户级权限规则 · 0.2.12

基线 `943d4f7`（`0.2.11`）。用户级 `~/.rcc/rules.json`（Windows `%LOCALAPPDATA%\.rcc\rules.json`）自动加载：缺失即空、严格校验、拒绝链接/重解析点、≤16 KiB/1..64 条；非法文件联网前失败；与 CLI/项目规则合并后仍取最严格结果且受 CLI 硬下限约束；`chat` 启动预校验。

| 专题 | 结论 |
|---|---|
|[37 用户级权限规则文件复核](37-user-rules.md)|缺失/空/非法/超限/非目录与三来源合并；Rust 85 + Python 182 = 267 测试通过，LLVM 行覆盖 91.88%|

## Hooks stdin 与超时 · 0.2.11

基线 `92865fc`（`0.2.10`）。hook 子进程 stdin 接收同一事件 JSON（字段上限 3800 字符、整体 ≤16 KiB），环境变量 `RCC_HOOK_EVENT/TOOL/PAYLOAD` 保留（payload 仍 1024 字符）；每条 hook 支持可选 `timeout_ms`（100..30000，默认 5000）；`shell::run_with_env_input` 用独立写线程避免 stdin 阻塞。

| 专题 | 结论 |
|---|---|
|[36 Hooks stdin 事件与单 hook 超时复核](36-hooks-stdin-timeout.md)|stdin 有界事件、环境变量兼容、写线程与进程树清理、`timeout_ms` 校验；Rust 84 + Python 181 = 265 测试通过，LLVM 行覆盖 91.89%|

## 项目规则信任 · 0.2.10

基线 `a5b37e7`（`0.2.9`）。新增显式 `--trust-rules DIR` 读取 `DIR/.rcc/rules.json`（拒绝链接/重解析点、严格校验、≤16 KiB、1..64 条），与 `--rules FILE` 合并后沿用 Deny > Ask > Allow 与 CLI 硬下限；`chat` 启动校验、随 `/clear`/切模型/恢复撤销，`--resume` 冲突拒绝。

| 专题 | 结论 |
|---|---|
|[35 项目权限规则文件复核](35-project-rules.md)|安全加载、合并最严格优先、聊天撤销与联网前错误拒绝；Rust 82 + Python 180 = 262 测试通过，LLVM 行覆盖 91.74%|

## 搜索路径过滤 · 0.2.9

基线 `faf3a11`（`0.2.8`）。`Glob`/`Grep` 规则改为在搜索时按实际候选文件路径过滤：Deny 隐藏文件；存在 Allow 规则时充当白名单；`decide_call` 只保留 CLI 硬下限，`cancellable_filtered` 在 glob/regex 前过滤并保持取消检查。

| 专题 | 结论 |
|---|---|
|[34 权限规则按实际文件过滤搜索复核](34-permission-path-filter.md)|逐候选路径过滤、Allow 白名单、取消语义与只读继承；Rust 80 + Python 178 = 258 测试通过，LLVM 行覆盖 91.65%；剩余边界转 PERM-03|

## 权限规则文件 · 0.2.8

基线 `47a5725`（`0.2.7`）。按 PERM-01/02 新增显式 `--rules FILE` 参数级规则（严格 JSON ≤16 KiB、1..64 条）；CLI flag 授权硬下限、Deny > Ask > Allow；`Edit`/`Write`/`Shell`/`Mcp` 的 allow 跳过六位确认但保留预览，子代理继承只读目标规则；剩余边界转 PERM-02。

| 专题 | 结论 |
|---|---|
|[33 权限规则文件复核](33-permission-rules.md)|参数级 glob、硬下限、Deny 优先、审批跳过与子代理继承；Rust 78 + Python 177 = 255 测试通过，LLVM 行覆盖 91.51%|

## MCP stdio · 0.2.7

基线 `8290520`（`0.2.6`）。按 `docs/21` 的 L7 路线让 `rcc mcp` 支持 stdio，新增 `--mcp-config FILE` 动态注册 `mcp__server__tool`、六位审批、16 KiB 结果预算与超时/取消远端通知；stdio 范围内关闭 MCP-01，剩余面转 MCP-02。

| 专题 | 结论 |
|---|---|
|[32 MCP stdio 与动态工具复核](32-mcp-stdio.md)|stdio 传输与外部 schema 校验、动态注册/Ask 审批、结果预算与取消通知；Rust 74 + Python 172 = 246 测试通过，LLVM 行覆盖 90.81%|

## 只读同步子代理 · 0.2.6

基线 `1342ea6`（`0.2.5`）。按 `docs/21` 的 L6 路线新增 `src/subagent.rs`、`tests/subagent.py`、`Kind::Subagent` / `ToolInput::Subagent` 与 `--allow-subagent`；归口 SUBAGENT-01（扩展边界）。

| 专题 | 结论 |
|---|---|
|[31 只读同步子代理复核](31-subagent-v0.md)|默认关闭、需只读父授权；子注册表只读三工具、独立上下文 4 轮、摘要 ≤8 KiB；Rust 71 + Python 164 = 235 测试通过，LLVM 行覆盖 91.28%|

## Hooks v0 · 0.2.5

基线 `1aa8af9`（`0.2.4`）。按 `docs/21` 的 L5 路线新增 `src/hooks.rs`、`tests/hooks.py` 与 `.rcc/hooks.json` 信任加载，增加 `Message::Meta` 与 `try_run` stop_hook 回调；归口 HOOK-01（扩展边界）。

| 专题 | 结论 |
|---|---|
|[30 Hooks v0 复核](30-hooks-v0.md)|显式信任与配置校验、Pre 阻断整批不执行、Post 仅告警、Stop meta 重试；Rust 66 + Python 159 = 225 测试通过，LLVM 行覆盖 91.17%|

## 会话元数据 · 0.2.4

基线 `804565b`（`0.2.3`）。按 `docs/21` 的 L4 路线为 `Pair` 增加向后兼容可选字段（tools / result_summary / compressed）并写入清理与保留策略文档；归口 STORE-01。

| 专题 | 结论 |
|---|---|
|[29 Pair 可选元数据复核](29-session-metadata.md)|旧日志默认空字段可读、空字段省略、压缩标记按实际摘录统计；Rust 61 + Python 151 = 212 测试通过，LLVM 行覆盖 91.02%|

## 上下文模板 · 0.2.3

基线 `1eb4f31`（`0.2.2`）。按 `docs/21` 的 L3 路线为 `/context` 增加百分比与 60%/80% 提示，并将本地压缩摘录改为七字段固定模板；仍不调模型、不自动压缩；边界登记为 CTX-01。

| 专题 | 结论 |
|---|---|
|[28 上下文预警与模板复核](28-context-hints-template.md)|阈值/百分比与七字段模板落地；小预算用 32/16/8/4 token 自适应；Rust 60 + Python 150 = 210 测试通过，LLVM 行覆盖 90.96%|

## 权限判定内核 · 0.2.2

基线 `160ec7f`（`0.2.1`）。按 `docs/21` 的 L2 路线收敛 `Allow/Ask/Deny` 规则、现有 CLI flag 等值翻译与会话内连续拒绝计数；规则/计数边界登记为 PERM-01。

| 专题 | 结论 |
|---|---|
|[27 权限判定内核复核](27-permission-kernel.md)|策略优先级、flag 翻译矩阵、拒绝计数与单入口接线完成；修掉写后权限未切换、借用冲突等；Rust 59 + Python 149 = 208 测试通过，LLVM 行覆盖 90.89%|

## Shell v0 · 0.2.1

基线 `6e53e33`。按 `docs/21` 的 L1 路线实现最小 Shell（授权、审批、超时、进程树清理），含改前风险清单与改后修复记录；未结边界登记为 SH-01。

| 专题 | 结论 |
|---|---|
|[26 Shell v0 复核](26-shell-v0.md)|Windows 命令引号、取消控制台、审批取消映射已修；Rust 55 + Python 147 = 202 测试通过；Windows A11 通过，Unix 未实测（REL-01）|

## 文档轮 · 0.2.0-dev.9

基线 `c49f2ca`。README 重构（HERO / 三步上手 / 能力一览 / 数字速览 / 完整文档折叠）、`docs/19-source-guide.md` 与 `docs/README.md` 的改前 / 改后复核；不改 `src/` 与 `tests/`。

|专题|结论|
|---|---|
|[25 文档与 README 复核](25-doc-round.md)|8 项改前发现已修（锚点、退出码口径、过滤名单、表述、源码引用、文档入口）；改后链接 / 锚点 / 计数复核通过|

## 第三批 · 0.2.0-dev.8

基线 `e0a16f0`。变异范围限于 Rust 二进制单测及八个选定条件。原生单测捕获 1/8，补强后同组 8/8。Python 端到端、ConPTY 和压力测量分开运行。未结项见 [OPEN-ITEMS](../OPEN-ITEMS.md)。

|专题|重点|
|---|---|
|[17 上下文](17-context.md)|精确输入上限、编辑模式不截断|
|[18 会话](18-session.md)|目录隔离与 LF 提交边界|
|[19 流](19-stream.md)|字节上限、拒答与工具互斥|
|[20 编辑](20-edit.md)|重叠命中、精确 64 KiB|
|[21 工具](21-tools.md)|CR-013：批量参数一致性|
|[22 审批](22-approval.md)|CR-014、015：管道审批和检查点格式|
|[23 驻留](23-soak.md)|同一进程 1,000 次回环调用|
|[24 发布](24-release.md)|测试口径与开发包|

## 第二批 · 0.2.0-dev.7

基线 `64c824d`，修复 `d11c4c0`。CR-011、CR-012 的失败样本已在基线复现，修复后通过。FS-01 与 CR-008 保留未结边界，参见[未结事项](../OPEN-ITEMS.md)。

|专题|结论|
|---|---|
|[09 文件提交](09-file-commit.md)|同一用户状态目录协调提交，外部写入仍有竞态|
|[10 恢复](10-restore.md)|CR-011 P1：残缺的编辑记录不再变成删除预览|
|[11 取消](11-cancellation.md)|扫描阶段 Ctrl+C，验证零模型请求|
|[12 会话压力](12-session-pressure.md)|十万对边界、工作集实测|
|[13 协议](13-protocol.md)|CR-012 P2：拒绝收尾后重新打开内容块|
|[14 架构](14-architecture.md)|提取协作取消、分离持久化记录|
|[15 变异测试](15-mutation.md)|Agent 主循环定向变异|
|[16 发布](16-release.md)|包内文档与统计口径|

## 第一批 · 0.2.0-dev.6

基线 `a731739`。以下八个专题属于一次审查批次，使用源码、隔离临时目录、回环模型和 Windows ConPTY。01–03 首批 6 个黑盒用例已在基线上验证失败，再验证修复。未运行真实供应商或跨平台测试。当前未决项只在[未结清单](../OPEN-ITEMS.md)维护。

|专题|编号与结论|
|---|---|
|[01 循环与副作用](01-agent-loop.md)|CR-001 P1：最后一轮不再派发写操作|
|[02 文件与会话](02-file-session.md)|CR-003 P1、CR-004 P2：先校验后切换、BOM 整段编辑|
|[03 协议与终端契约](03-provider-terminal.md)|CR-002 P1、CR-005/006/007 P2：拒答、退出码、输入提示、文本回放|
|[04 内存与所有权](04-memory.md)|CR-009 P3：执行层直接使用类型化工具参数|
|[05 并发与取消](05-concurrency.md)|CR-008 P2：读取和审批已扩展取消，快照阶段仍开放|
|[06 预算和历史](06-context.md)|混合内容回放成本、日志和上下文边界|
|[07 测试有效性](07-testing.md)|回归矩阵与基线断言变化|
|[08 架构、文档与发布](08-architecture.md)|CR-010 P3：会话作用域统一重置；嵌套报告随包交付|

优先级：P0 阻止发布，P1 影响任务正确性，P2 边界和用户契约，P3 工程维护性。见[验收标准](../QUALITY.md)。

## 修复与复测

修复提交 `43cfb95`。原 10 项中 9 项按本轮契约关闭，CR-008 保留未结。Windows x64 MSVC：`scripts/verify.py` 的格式、严格 Clippy、36 个 Rust 测试、120 个 Python 测试均通过，Debug/Release 重复执行不重复计数。MSVC 发布目标另跑 120 项与 ConPTY。包含伪终端插桩时 LLVM 行覆盖 3058/3285（93.09%），函数 95.72%，区域 89.15%，通过 85% 门禁；包含内联单测，无分支覆盖率。当前 156 个独立测试，较基线增加 19 项。真实模型、非 Windows 目标和远程 CI 未验收。
