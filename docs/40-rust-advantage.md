# 40 · Rust 版同机对照：启动、内存、体积与搜索吞吐

日期：2026-12-30 · 版本：`0.2.18` · 平台：Windows x86_64 MSVC（实测） · 基线：`e467496` 之后的 `0.2.18` 工作树

> 更新（2026-12-31，`0.3.5`）：L11 已把 `files::Scan::visit` 改为 `ignore::WalkBuilder::build_parallel()`，在新增的三组 corpus（2000/5000/2500 文件，4.10–16.50 MB）上直调扫描实测 **4.44× / 4.13× / 4.55×**，五条 CLI 命令输出与 `0.3.4` 逐字节一致；详见 [46 · 搜索并行化](46-search-parallel.md)。下文实验二仍是 `0.2.18` 当时的最小程序基准记录，保留作历史对照。
>
> 更新（2026-12-31，`0.3.8`）：L12 已把上下文压缩收成三级级联，显式 `/compact model` opt-in 模型摘要落地（无工具一次调用、输入/输出有界、失败回退本地模板）；`0.3.7` 又补上已有摘要的增量合并（`Previous summary` + 新增旧 pair，无新 pair 不调用，合并失败保留旧摘要）；`0.3.8` 补上显式 `/compact model refresh` 与 `/context` 的 `summary_pairs/summary_tokens/summary_used`；下文“模型摘要缺口”已部分兑现，默认路径仍不自动调用模型，详见 [47 · 级联压缩](47-cascade-compaction.md)、[48 · 模型摘要增量合并](48-model-summary-merge.md) 与 [49 · 模型摘要刷新与可见性](49-model-summary-refresh.md)。

对应 [02 · 实施计划](02-plan.md) 最后一节"以后如何判断 Rust 版值得继续投入"：同机、同一组固定响应、相同目录与构建配置，分别记录 Java JAR、Native 与 Rust release 的启动时间、峰值内存、取消延迟、产物大小与构建耗时，区分首次与后续运行，记录样本数、中位数和 P95，缺测项标注原因。本文是首次落盘的对照记录；它不是验收，也不替代 REL-01。

## 对照对象

| 代号 | 产物 | 版本 | 说明 |
|---|---|---|---|
| rcc | `target/release/rcc.exe` | `0.2.18` | 本仓库，rustc `1.101.0`，`cargo build --release --locked` |
| jcc-native | `j-claude-code/dist/jcc-0.5.0/jcc.exe` | `0.5.0` | Java 版 GraalVM native-image 历史产物；仓库里**没有**更新的 native 产物 |
| jcc-jar | `j-claude-code/dist/jcc-0.9.0/jcc.jar` | `0.9.0` | Java 版最新发布 JAR，经 `JDK 21.0.2`（`D:/software/jdk-21.0.2`）运行 |

三个版本的功能面不同（jcc `0.9.0` 为 14 工具 / 29 命令，rcc 为 7 工具 / 16 命令），本文只比较**语言运行时决定的部分**，不比较功能。

## 实验一 · 启动时间、峰值内存与产物大小

命令固定为 `--version`（三者都支持、无副作用、不触网、不读会话），cwd 固定，每个目标预热 3 次后采样 60 次，同时记录一个空进程（`cmd /c exit 0`）作为 spawn 开销基线。峰值通过进程句柄在退出后读 `PROCESS_MEMORY_COUNTERS`。

| 目标 | 中位数 | P95 | 最小 | 峰值工作集 | 峰值提交 | 产物 |
|---|---|---|---|---|---|---|
| （基线）空进程 | 20.2 ms | 24.3 ms | 12.8 ms | — | — | — |
| **rcc** | **20.1 ms** | **24.0 ms** | **12.6 ms** | **7.2 MB** | **1.2 MB** | **9.81 MB** |
| jcc-native | 31.8 ms | 37.7 ms | 21.3 ms | 18.4 MB | 25.9 MB | 54.77 MB |
| jcc-jar | 293.2 ms | 341.5 ms | 249.7 ms | 68.2 MB | 1150.0 MB | 5.09 MB + JDK |

减去基线后的自身开销：**rcc ≈ 0 ms**（与空进程在统计上不可区分，自身启动淹没在测量噪声里）、jcc-native ≈ 12 ms、jcc-jar ≈ 273 ms。两次独立运行（基线分别为 17.9 与 20.2 ms）均得到同一结论；峰值工作集与提交两次**完全一致**，绝对毫秒随系统负载漂移，因此以减基线后的相对值为准。

读法：

- rcc 的启动开销低于本方法可分辨的下限（约 1 ms）。这意味着它可以被当作原语反复拉起——shell 脚本里的 `rcc -p`、git hook、CI step——而不会有"启动税"的体感。
- 这一优势在 rcc 自身会放大：Hooks v0 的每条 hook 都是启动一个子进程，一条 PreToolUse 链最多 16 条。用 rcc 写 hook 与用 JVM 系工具写 hook，纯启动开销相差一到两个数量级。
- 峰值提交一栏 jcc-jar 预留了 1.15 GB 虚拟地址空间（JVM 堆默认值），即使实际工作集只有 68 MB；在内存紧张或容器限额小的环境里，这是另一类风险。
- 产物：rcc 单文件 9.81 MB，不需要运行时；jcc-jar 5.09 MB 但必须搭配 JDK。

复现：`python scripts/compare_java.py --java-native <jcc.exe> --jdk <java.exe> --java-jar <jcc.jar>`，`--runs`/`--warmup` 可调，`--json` 落原始数据。脚本只用标准库，路径全部参数化。

## 实验二 · 搜索吞吐

三个最小程序在同一 corpus 上执行同一正则，三者输出**完全一致**（5,530 文件 / 502 匹配），证明正确性相同、只比速度。

- corpus：`~/.cargo/registry/src`（本机 197 个 crate 解包源码），8,032 文件 / 5,794 个 `.rs` / 122 MB / 1,685 目录；跳过 >64 KiB 的文件（与 rcc `files::LIMIT` 一致）。
- 正则：`unsafe impl`。每个程序预热 1 次后运行 3 次取中位数。

| 实现 | 模拟对象 | 中位数 | 相对 |
|---|---|---|---|
| Java：`Files.walk` → `BufferedReader.readLine` → `Pattern.find`，单线程 | jcc `GrepTool.invoke` | 1,377 ms | 1× |
| Rust：递归 `fs::read_dir` → `read_to_string` → `regex::Regex::is_match`，单线程 | rcc `files::Scan::visit`（0.2.18 现状） | 865 ms | 1.6× |
| Rust：`ignore::WalkBuilder::build_parallel` + 同一 `regex`，20 线程 | rcc 可达（0.2.18 未兑现；`0.3.5` 已按 [46](46-search-parallel.md) 落地） | **124 ms** | **11×** |

口径说明：这是**基准程序**对比——用最小程序复现两边工具的核心遍历/匹配模式，不是 rcc 与 jcc 的端到端对比（jcc 的 Grep 只能由模型触发，没有 CLI 直达入口；rcc 的 Grep 搜的是内存快照，扫描阶段才是对应物）。数字说明的是遍历与匹配栈的差距，不是两个产品在某个会话里的耗时。

读法：

- rcc 现状已经比 Java 快 1.6×，来自 `regex` crate 的 SIMD 与更低的 I/O 开销。
- 但 rcc **只用了 `ignore` crate 的 `Gitignore` 匹配器，没有用它的 `WalkBuilder` 并行遍历器**——后者正是 ripgrep 快的核心。`files.rs` 的 `Scan::visit` 是单线程手写递归。这一项改动集中在一个函数，`WalkBuilder` 自带 `git_ignore`，现有 `Gitignore` 规则可原样保留，预期 7× 扫描加速。**`0.3.5` 已兑现为自定义过滤 + `build_parallel()`**（为保持 `.gitignore` 安全校验/深度/预算语义关闭了库自带过滤）；三组新增 corpus 直调扫描实测 4.44× / 4.13× / 4.55×（8 线程封顶，见 [46](46-search-parallel.md)）；未直接复用本实验 20 线程 124 ms 的数字作为产品指标。
- 两者都停在**全量读入内存**（rcc）或**每次 Grep 重新遍历**（jcc）两种极端；前者有 16 MiB / 10,000 文件上限，中等 monorepo 直接 `Project exceeds scan budget`。

复现：三个程序源码见附录，`javac GrepBench.java` 后 `java -cp . GrepBench <corpus> 'unsafe impl'`；Rust 两个 bin 放进一个 `cargo new`（依赖 `regex = "1"`、`ignore = "0.4"`，release + LTO），`serial <corpus> 'unsafe impl'` 与 `parallel <corpus> 'unsafe impl'`。

## 缺测项与原因

| 项 | 原因 |
|---|---|
| 首次冷启动 | 三个二进制在正式采样前都已被 `--version` 验证调用预热过文件缓存；本机无法在不重启的情况下清空缓存，故只报告稳态。 |
| 取消延迟 | 需要本机回环模拟服务让三者都进入"等待模型首帧"状态；jcc 侧没有现成的回环夹具，搭建超出本轮范围。 |
| 构建耗时 | rcc 全量 24 分钟（含 15 分钟依赖下载，编译约 9 分钟），增量约 15 秒；jcc 的 Maven 与 GraalVM native-image 本轮未重新构建，不引用旧数据代替。 |
| Linux / macOS | 本机只有 Windows；见 REL-01。 |
| jcc `0.9.0` 的 native 产物 | 仓库里只有 `0.5.0` 的 native exe；`0.9.0` 只有 JAR。native 列的数字属于 `0.5.0`，功能面小于当前 Java 版。 |

## 解读：哪些已经赢、哪些还没兑现

**已经赢（运行时有无决定的，Java 侧无法通过优化追平）**

1. 启动开销低于 1 ms，与空进程不可区分。
2. 峰值工作集 7.2 MB（native 2.6×，jar 9.5×），峰值提交 1.2 MB（jar 958×）。
3. 单文件 9.81 MB，零运行时依赖。

**能赢但当时还没兑现（实测证明可行）**

4. 搜索并行化：`Scan::visit` → `WalkBuilder::build_parallel()`，预期 7×。需处理 `Files` 按 key 排序保证确定性、取消信号映射到 `WalkState::Quit`、`seen` 计数改原子。**已由 `0.3.5` 落地**：三组同 corpus 直调扫描 4.13–4.55×，见 [46](46-search-parallel.md)。
5. 精确 token 计数：rcc 与 jcc 的 `TokenEstimator` 都是估算（前者 UTF-8 字节近似，后者码点分类 ±30%），Rust 生态有 `tokenizers` crate 可做到精确。**但实测可行不等于该做**——见下节"性能优势不等于核心下注"，此项已降级。

**结构性优势（Java 做不到或做起来很痛苦）**

6. OS 级沙箱：Windows Job Object / AppContainer、Linux landlock + seccomp——JVM 自身需要大量系统调用，native-image 对 JNI 有限制。对应 SH-01，也是 M4 的真正内容。
7. 类型状态机权限：`Unauthorized<T>` → `Authorized<T>` 只能经 `authorize()` 转换，读文件函数签名只接受后者，**编译期**排除未授权读取。Java 只能运行时检查。对应 `permissions.rs` 的运行时 `precheck`。
8. 并发工具 + `Send`/`Sync`：并行 Read/Glob/Grep 时编译期排除数据竞争。对应 ADR-002 的同步串行。
9. 交叉编译与 wasm：`cargo build --target x86_64-unknown-linux-musl` 一条命令；GraalVM native 交叉编译很痛苦；wasm 不可能。

## 建议路线（按投入产出比）

| 梯队 | 项 | 为什么排这里 |
|---|---|---|
| 一 | 搜索并行化（已由 `0.3.5` 落地） | 一个函数的改动，实测 4.13–4.55× 可写进 README；不改变快照语义；见 [46](46-search-parallel.md) |
| 二 | 大仓库流式搜索 | 用 `grep-searcher` 按需读文件突破 16 MiB 上限；但要重新设计快照的安全语义（路径快照 + 按需读取），是设计变更 |
| 二 | 类型状态机权限 | 重构 `permissions.rs`，rcc 代码量小做得动 |
| 三 | Windows Job Object 沙箱 | M4 核心，Java 做不到；工作量大，需单独设计 |

**不做**：追 jcc 的 29 个斜杠命令、TUI、`--serve`——Java 已经做了，Rust 做了也没有代差，只多消耗维护成本。

## 性能优势不等于核心下注

Claude Code 的核心下注是**把复杂度交给模型和上下文**：工具少而通用，"怎么做"的知识放进上下文让模型自己推理，harness 只管生命周期点与边界，不做规划器、分解器或启发式压缩。按这个标准重新审视上面的路线，并修正一条建议：

- **精确 tokenizer 降级**。它在 harness 侧做更精细的上下文估算，而 Claude Code 的做法是让模型自己摘要。rcc 真正的缺口是 CTX-01 的"模型摘要"，不是估算精度——估算再准也替代不了语义压缩。`0.3.6` 已落地显式 `/compact model` opt-in 模型摘要（[47](47-cascade-compaction.md)），默认仍不自动调用模型；真实摘要质量待有 key 验证。
- **并行搜索、沙箱、类型状态机保留**。它们是性能与安全边界，与核心下注正交：Rust 让边界更便宜，但不应让 harness 更"聪明"。

rcc 的"确定性边界"哲学（整批校验、取消优先、显式授权、写单调用）是对的，但它目前把两件事混在一起：**限制模型的动作**（权限内核，正确）和**限制模型的知识**（上下文，适得其反）。对照 Claude Code，rcc 在"模型知道什么"上每个维度都是保守的：

| 上下文维度 | rcc 现状 | 与核心下注的差距 |
|---|---|---|
| 工具描述 | 约束导向："Run one shell command… output is bounded" | 应是能力导向：什么时候用、怎么组合、注意事项——这是最便宜的上下文。**已由 `0.3.2` 落地**（[43](43-tool-descriptions.md)），真实模型重跑 8/8 |
| 项目约定 `RCC.md` | 需 `--trust-rcc` 显式信任，且不能与 `--allow-edit` 同用 | Claude Code 自动读 `CLAUDE.md`；可改为默认注入 + 显式关闭 + `/doctor` 可见。**已由 `0.3.3` 落地**（[44](44-rcc-md-default.md)）：`--root` 自动注入、`RCC_NO_RCC=1` 关闭、`/doctor` 显示来源/大小、可与 `--allow-edit` 同用 |
| Skills | 只能用户 `/skill NAME` 展开，模型不可发现 | 应把"名字 + 描述索引"放进上下文，正文按调用展开，保留 `--trust-skills`（[21](21-harness-5-rounds.md) D5.3 留的口子）。**已由 `0.3.4` 落地**（[45](45-skills-discoverable.md)）：系统提示索引 + 只读 `Skill` 工具按调用加载正文，索引 4 KiB/结果 32 KiB 上限，编辑/Shell 关闭，子代理不开放 |
| 压缩 | 固定模板，自标 `no model call`、`Completed: not inferred` | 应让模型摘要，harness 只管预算与失败回退（CTX-01 的 opt-in 设计）。**已由 `0.3.6` 落地显式 opt-in 模型摘要**（[47](47-cascade-compaction.md)）：旧工具输出截短 → 本地模板摘录 → `/compact model` 无工具一次摘要，失败回退本地模板；默认不自动调用模型 |

这四项没有一项需要 Rust 的性能优势，但每一项都直接影响模型在 rcc 里的表现。**如果只能做一件事，先改工具描述**：只改 `tools.rs` 里的字符串，不加依赖、不改逻辑、零风险，却是模型每一轮都读到的上下文。

**循环本身已经做对了。** 用同一把尺子量 rcc 的 Agent Loop，两个核心判据都符合：

| 判据 | Claude Code 的做法 | rcc 现状 |
|---|---|---|
| 错误处理 | 框架不理解错误，只忠实传递；理解和应对交给模型 | `provider.rs:85` 的 `Outcome::Content(text) \| Outcome::Failed(text) => text.as_str()`——成功与失败是同一个 or-pattern，文本原样进 `role:tool`；`lib.rs`/`provider.rs`/`main.rs` 里没有任何 retry、backoff 或错误分类；工具 `Err`、hook 原因、超时、审批拒绝都是一句话喂回 |
| 停止条件 | 模型不再请求工具、直接给出回复，即视为完成 | `Stop::End(answer)` 即 `Status::Complete`；附加的只有非空校验（协议）、预算耗尽（边界）和 Stop hook 阻断（用户扩展，经 `Meta` 喂回后继续），没有框架侧的"完成判定" |

所以 rcc 的问题是**局部的**：loop 内部是对的，loop 外围的上下文准备是保守的。这也划清了 Rust 性能优势的位置——它能让边界更便宜、搜索更快，但 rcc 下一步最值钱的东西不在 Rust 里，在工具描述、`RCC.md`、Skills 和模型摘要这四段上下文里。

## 引用边界

- Java 版行号与版本以 `j-claude-code` 本地 master `0108793` 为准，本文只读取其 `README.md`、`docs/OPEN-ITEMS.md`、`GrepTool.java`、`TokenEstimator.java` 与 `dist/` 产物，未修改、未重新构建。
- 本文所有数字来自本机一次会话内的实测，不是 CI 产物；换机器需重跑脚本，不引用本文数字代替。
- 实验二是基准程序，不是产品端到端；解读时不要把它当作"rcc 比 jcc 快 11×"。

## 附录 · 搜索基准程序源码

### GrepBench.java（模拟 jcc `GrepTool`）

```java
import java.io.BufferedReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.List;
import java.util.stream.Stream;
import java.util.regex.Pattern;

public class GrepBench {
    public static void main(String[] args) throws Exception {
        Path root = Path.of(args[0]);
        Pattern pattern = Pattern.compile(args[1]);
        long t0 = System.nanoTime();
        List<Path> list;
        try (Stream<Path> walk = Files.walk(root)) {
            list = walk.filter(Files::isRegularFile).filter(p -> p.toString().endsWith(".rs")).toList();
        }
        long files = 0, matches = 0;
        for (Path f : list) {
            if (Files.size(f) > 65536) continue;
            files++;
            try (BufferedReader r = Files.newBufferedReader(f, StandardCharsets.UTF_8)) {
                String line;
                while ((line = r.readLine()) != null) {
                    if (pattern.matcher(line).find()) matches++;
                }
            } catch (Exception e) {}
        }
        System.out.printf("files=%d matches=%d %d ms%n", files, matches, (System.nanoTime() - t0) / 1_000_000);
    }
}
```

### serial.rs（模拟 rcc `Scan::visit` 现状）

```rust
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(m) = p.symlink_metadata() else { continue };
        if m.is_dir() { walk(&p, out); }
        else if p.extension().is_some_and(|e| e == "rs") { out.push(p); }
    }
}

fn main() {
    let root = std::env::args().nth(1).unwrap();
    let pat = std::env::args().nth(2).unwrap();
    let t0 = std::time::Instant::now();
    let re = Regex::new(&pat).unwrap();
    let mut files = Vec::new();
    walk(Path::new(&root), &mut files);
    let (mut nf, mut nm) = (0usize, 0usize);
    for f in &files {
        let Ok(text) = fs::read_to_string(f) else { continue };
        if text.len() > 65536 { continue; }
        nf += 1;
        for line in text.lines() { if re.is_match(line) { nm += 1; } }
    }
    println!("files={nf} matches={nm} {} ms", t0.elapsed().as_millis());
}
```

### parallel.rs（rcc 可达：`WalkBuilder` 并行）

```rust
use ignore::WalkBuilder;
use regex::Regex;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn main() {
    let root = std::env::args().nth(1).unwrap();
    let pat = std::env::args().nth(2).unwrap();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let t0 = std::time::Instant::now();
    let re = Arc::new(Regex::new(&pat).unwrap());
    let (nf, nm) = (AtomicUsize::new(0), AtomicUsize::new(0));
    WalkBuilder::new(&root).hidden(false).git_ignore(false).threads(threads)
        .build_parallel().run(|| {
            let re = re.clone();
            let (nf, nm) = (&nf, &nm);
            Box::new(move |entry| {
                let Ok(entry) = entry else { return ignore::WalkState::Continue };
                if !entry.file_type().is_some_and(|t| t.is_file()) { return ignore::WalkState::Continue; }
                if !entry.path().extension().is_some_and(|e| e == "rs") { return ignore::WalkState::Continue; }
                let Ok(text) = std::fs::read_to_string(entry.path()) else { return ignore::WalkState::Continue };
                if text.len() > 65536 { return ignore::WalkState::Continue; }
                nf.fetch_add(1, Ordering::Relaxed);
                let mut n = 0;
                for line in text.lines() { if re.is_match(line) { n += 1; } }
                nm.fetch_add(n, Ordering::Relaxed);
                ignore::WalkState::Continue
            })
        });
    println!("files={} matches={} {} ms", nf.load(Ordering::Relaxed), nm.load(Ordering::Relaxed), t0.elapsed().as_millis());
}
```
