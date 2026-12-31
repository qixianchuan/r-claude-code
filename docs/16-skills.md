# R161–180 · 显式技能与本地知识

## 学习与设计

| 工作项 | 依据与取舍 | 验收 |
|---|---|---|
|161–164|Java `cli/Skills.java:15–62` 分用户、项目目录；[Agent Skills 规范](https://github.com/agentskills/agentskills/blob/main/docs/specification.mdx) 定义名称、描述和参考文件；[Claude Code](https://code.claude.com/docs/en/skills.md) 使用目录与参数；[Codex discovery](https://github.com/openai/codex/blob/cfbdbdcc4a6308425c91e70d30fca332f1bdd530/codex-rs/ext/skills/src/loader/discovery.rs) 限制扫描规模|只实现静态 Markdown 子集；不执行脚本、命令插值或远程下载|
|165–166|UTF-8 SKILL.md，YAML 头只解析 name、description，其他字段不能授权|名称匹配目录；异常条目跳过，错误不回显文件内容|
|167–170|内置、用户 `.rcc/skills`、显式项目根；逐层拒绝链接，限制深度和数量|列表显示来源，重名要求限定来源，不能自动覆盖|
|171–174|`skills`、`/skills` 本地列举与预览，`skill`、`/skill` 点名发送|分离原始命令和展开文本，只保存命令和回答；仅注入本次任务|
|175–177|单个可选 `--ref NAME.md` 从技能 references 读取。`--trust-skills DIR` 仅在本次聊天开放项目技能。上下文随问题计入预算|不隐式加载引用、不能扩大工具权限；技能禁止与编辑授权同用；切换、清空、恢复时撤销信任|
|178–180|编译内置学习驱动与代码审阅示例，附示范参考文件|双协议、异常路径、隔离用户目录、回归、ConPTY、LLVM、发布包|

目录只扫描一层。技能正文和参考资料作为用户层文本发送，模型回答可能复述这些内容。目录应保持稳定；路径检查不能对抗并发替换。信任参数是单独的目录参数，不改变 `--root` 的文件权限。

## 使用与复核

1. `rcc skills` 或 `/skills` 列出来源、名称和描述；`rcc skills builtin:rust-review` 离线显示正文。发现阶段按有界缓冲区解析文件头，只有选中的正文需要成功解码。单个损坏条目会提示并跳过；来源根为链接或超过 256 项时拒绝本次扫描，避免错误匹配到同名条目。
2. 用 `rcc chat --trust-skills .` 显式选择当前目录中的 `.rcc/skills`，不会搜索上级目录。`/skill project:demo --ref notes.md 查找遗漏的测试` 把该技能的 `references/notes.md` 和任务作为用户输入发送。正文与参数按段拼接，参数中出现的 `$ARGUMENTS`、代码块和命令不执行；不支持平台专有 Front Matter 行为。
3. 只有普通聊天已授权的只读工具可用。技能不能修改审批模式、增加工具或选择模型。`--root` 下的 `RCC.md` 自动注入（`0.3.3` 起，`RCC_NO_RCC=1` 关闭）独立于技能且不授权工具。未授权读取项目技能不代表其他显式文件共享方式不能读取这些文件。授权结束时清空项目来源；已记录的问答仍按会话规则保留。
4. `learning-driven-development` 和 `rust-review` 以 `include_str!` 编入程序。开发包附带可复制的源文件；修改解压包中的副本不会替换内置版本，需装入用户或项目技能目录并使用对应来源名。

`tests/skills.py` 使用临时用户与项目目录。本机 14 项专项验证通过，覆盖无密钥离线列表、来源冲突、会话不重放正文、显式引用、损坏 YAML、延迟解码、扫描规模、Windows Junction、上下文上限、清除授权、切换模型、编辑隔离、只读权限与两种协议。没有请求真实模型或运行外部技能脚本。
