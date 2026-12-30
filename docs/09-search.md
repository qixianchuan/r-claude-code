# R21–40 · 只读仓库理解：学习与验收计划

学习基线：[ripgrep 14.1.1 搜索](https://github.com/BurntSushi/ripgrep/blob/14.1.1/crates/core/search.rs) 把输入、匹配器和接收结果的 sink 分开；[ignore](https://github.com/BurntSushi/ripgrep/blob/14.1.1/crates/ignore/src/walk.rs) 支持遍历过滤、深度和链接设置；[globset](https://github.com/BurntSushi/ripgrep/blob/14.1.1/crates/globset/src/glob.rs) 可约束分隔符。Java `GlobTool.java:33,104–118`、`GrepTool.java:38–42,93–146` 提供输出限制与对照依据。仅研究接口与行为。

|轮次|学习问题 → 计划|验收|
|---|---|---|
|21|搜索输入与输出分离 → 扫描一次，工具复用不可变快照|本地命令无需密钥|
|22|目录链可能离开根 → 切断链接、构建目录和隐藏项|根外文件、Junction 不出现|
|23|忽略规则有层级 → 仅使用项目内 .gitignore|嵌套与反选测试|
|24|星号跨目录语义 → literal_separator|单层与递归匹配不同|
|25|稳定展示 → 按相对路径排序|Glob 空集和错误|
|26|正则编译成本 → 长度和编译内存上限|非法表达式不崩溃|
|27|行定位 → 路径、从 1 开始的行号|CRLF 命中|
|28|编码歧义 → UTF-8/带 BOM、带 BOM UTF-16 LE/BE，拒绝二进制|中文和非法编码|
|29|结果规模 → 行数、字符与字节三重限制|截断可见|
|30|仓库规模 → 合成目录基准|记录样本、计时与环境|
|31|调用形态 → 统一 Tool 接口|三种只读操作|
|32|工具发现 → 静态注册表|未知工具拒绝|
|33|参数校验 → Schema 和解析共用注册项|错误字段拒绝|
|34|执行过程 → 可选 stderr 事件|不记录参数和正文|
|35|并行结果可能乱序 → 每组最多四项，按输入顺序提交|混合批次 ID 对齐|
|36|每次审批 → 明确指定授权范围|未授权拒绝|
|37|项目级信任 → --root 和 --share-project 同时指定，仅本次有效|与逐文件授权互斥|
|38|工具链路 → Glob/Grep/Read 交互|模拟服务验证第二轮|
|39|Java 对照 → 复核结果上限和差异|固定样本与源码比较|
|40|阶段验收 → 全量回归，复核发布包|Windows CLI 和 HTTP|

设计取舍：本地 `glob` / `grep` 不联网。项目模式明确授权整个过滤后的快照；可能向模型发送路径和内容，过滤规则不能识别所有秘密。只对可信、稳定的本地目录使用。旧模式不扩大范围。遇到容量不足拒绝整个项目，避免静默丢失尾部。单个过大文件与不可解码内容跳过。

## 实施与复核 · Windows x64 MSVC，2026-12-30

- R21–29：`files.rs` 手动逐层检查后加载 `ignore::gitignore`，以便在读取规则前拒绝链接；不读取用户全局规则和根目录外的父规则。跳过点开头路径、Windows 隐藏属性、重解析点、`target/node_modules/build/dist/vendor/__pycache__`、`.pem/.key` 后缀和 `id_rsa/id_ed25519/credentials/credentials.json`。`tests/search.py` 验证反选、Junction、编码、字节和总容量限制。授权根自身解析至真实路径，目录在扫描时必须稳定。
- R30：`38d749b`，PowerShell 设置 `$env:RCC_TEST_RELEASE='1'` 后运行 `python tests/search.py --bench`。2,000 个 2,048 字节合成文件，匹配 256,000 行。五次启动至输出耗时 2443.1、898.4、1003.4、920.1、1007.4 ms，中位数 1003.4 ms。包含遍历、读取、匹配与打印，未清理系统缓存；不代表真实仓库或与 Java 的速度比较。
- R31–35：`tools.rs` 以 Kind 注册三种工具；Schema、参数解析和请求回放核对字段。只读组最多 4 个作用域线程，按原位取回；`test_r31_r35_project_tools` 在同轮发送 5 项，检查结果顺序及事件内容。在线调度取代 ADR-002 的串行假设，离线模拟保持串行。库层 Read 结构改为 Call，旧的 Rust 库调用方需迁移。
- R36–38：`test_r36_r37_permissions` 检查根、项目授权、逐文件授权与未声明工具；`test_r38_follow_up_read` 依次模拟 Glob → Read → 回答。审批仅提供启动参数，不记住受信项目，不提供交互式弹窗。
- R39：静态对照 Java `GlobToolTest` 和 `GrepToolTest`，本机命令路径无 java，未运行 Java。复用空结果、非法模式、路径行号和 200/100 上限语义。差异：Rust 按完整相对路径排序；单文件 64 KiB（Java Grep 上限 4 MiB）；Rust 正则不支持环视和反向引用；截断提示、空白模式和文案不保证一致。
- R40：`cargo fmt --check`、严格 Clippy、`cargo test --locked --offline` 8 项及 release 构建通过。`tests/network.py` 19 项、`tests/search.py` 6 项分别在 debug/release 通过，共 33 个独立测试。Windows 发布程序 5,442,048 字节。还未在其他操作系统或真实模型账号上验收。
