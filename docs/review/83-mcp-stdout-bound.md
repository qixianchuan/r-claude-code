# 83 · MCP stdio 响应读取上限复核

日期：2027-01-01 · 版本：`0.3.38` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[79 · MCP stdio 响应读取上限](../79-mcp-stdout-bound.md)、[OPEN-ITEMS · MCP-02](../OPEN-ITEMS.md)。

## 一、范围

`src/mcp/mod.rs` 的 `MAX_STDOUT_BYTES`、`BoundedStdout<R>`、`spawn_stdio` 与单测 `stdout_is_bounded`；`tests/mcp_stdio.py` 的 `flood` 模式与一条端到端用例；版本 `0.3.38`。不改协议库、不加依赖；结果截断、审批、超时与取消逻辑均不动。

## 二、修前失败样本

在未改动的 `0.3.37` 程序上，`test_stdio_oversized_response_is_refused` 失败：模拟服务器回送 6 MiB 的工具描述，`rcc mcp … list` 以退出码 0 正常结束，而用例期望协议错误（退出码 3）。

## 三、风险与决策

1. **风险：上限误伤合法的大回复。** 决策：上限取 4 MiB，是"64 个工具 × 每个 16 KiB 参数定义"这一合法最大值的四倍。
2. **风险：只改命令行路径，漏掉 Agent 对话路径。** 实现期发现同样的标准输出接法有三处；决策：把上限加在 `spawn_stdio` 的返回值上，三处与将来的调用点一并覆盖。
3. **风险：越界时已经读到的字节造成额外占用。** 决策：在返回错误的同一次读取里丢弃它们，最多多读一个缓冲区，并由单测断言交付的字节数不超过上限。

## 四、实现期修正

- 读取器的轮询返回值最初用 `?` 处理，留下未使用的结果；改为 `ready!(…)?`。
- 新单测最初插在原有 `#[test]` 标记与它的函数之间，导致标记错位；已调整。
- 新单测里一处断言把"越过上限的那次读取"算成了成功读取，另一处的类型转换缺少括号；均已改正。

## 五、结果

- `python scripts/verify.py`：格式、严格 Clippy、Rust 测试全部通过；Debug 与 Release 两轮 Python 套件各 `Ran 233 tests ... OK`。
- Rust **132 单测**（+1：`stdout_is_bounded`）+ **11** 离线集成；Python **233**（+1：`test_stdio_oversized_response_is_refused`）。
- `python scripts/coverage.py`：LLVM 行覆盖 **9721/10478 = 92.78%**（门禁 85%）。
- Release `rcc 0.3.38`，**10,833,408 字节（10.33 MiB）**。
- 两个脚本都从没有控制台的宿主启动，全程可见控制台窗口数 0。

## 六、未实测与边界

- 上限以内的回复仍会整包读入并解析；真实服务器常见的回复体积与读到上限时的内存峰值没有测量。
- 工具描述长度没有单独上限；Unix 未实测。
