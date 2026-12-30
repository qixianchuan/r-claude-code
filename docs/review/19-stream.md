# 19 · SSE 上限和拒答

基线 `Stream::push` 的 `>` 改为 `>=`、`merge` 的 `|=` 改为 `&=` 均未被二进制单测捕获。新增 `exact_response_ceiling` 从 4 MiB 减一的计数起步，准确接受最后一个字节并拒绝下一个。真实大响应仍由 Python 回环服务复核。

`refusal_survives_empty_frames` 把拒答、空增量和工具请求拆成三个独立事件，要求最后一帧报协议错误，防止空帧清除拒答状态。另有端到端测试检查没有派发第二次网络请求。
