# 91 · 会话另存快照与按路径恢复（STORE-02）

日期：2027-01-02 · 版本：`0.3.50` · 平台：Windows 11 x86_64 MSVC（本地实测）

对应需求：[OPEN-ITEMS · STORE-02](OPEN-ITEMS.md)（“保存到替代路径并可恢复”）。本批给 `rcc chat` 增加 `/save PATH` 另存快照，并让 `--resume` 与 `/resume` 接受快照路径：快照是写入任意路径的独立 JSONL 文件，恢复后新对话继续追加到快照本身，原会话日志保持不变。

## 一、问题

| # | 现象 | 后果 |
|---|---|---|
| 1 | `0.3.49` 的 `/save` 只能对降级会话重试写回标准日志，不能把当前会话写到别的路径 | 标准日志损坏、写不进去或用户想留备份时，没有导出当前内存会话的办法，无法换路径保留 |
| 2 | `--resume` 与 `/resume` 只接受 16 位会话 ID，并从 `~/.rcc/sessions/` 读取 | 快照写在任意位置后无法再打开，`/save PATH` 只能写不能读 |
| 3 | 快照必须与标准会话区分开 | 不能让快照混进 `/sessions` 列表或被 `sessions prune` 删除，恢复后也不能继续写原日志造成两份分叉 |
| 4 | 另存目标可能已存在、父目录不存在或写到一半失败 | 需要拒绝覆盖既有文件，并且失败时不留下半截快照或破坏原日志 |

## 二、行为

1. `/save`（无参数）保持原样：仅在降级（`save_failed`）时调用 `retry_save` 重试写回标准日志。
2. `/save PATH`：`--no-save` 下拒绝并输出 `Saving is disabled by --no-save`；空路径输出 `Usage: /save [PATH]`；会话没有任何 pair 时输出 `No pairs to save` 且不创建文件；身份取 `saved_identity()`（已恢复会话的 endpoint/model），否则取当前引擎 provider 的 identity，两者都没有时输出 `Save failed`。
3. 成功时把 `Saved N pairs to PATH (session ID); resume with: rcc --resume PATH` 经 `print_safe` 写到 stdout；`ID` 是新快照的 `s-` 加 16 位字母数字 id，与快照 meta 的 `id` 一致。所有失败信息写到 stderr。
4. `session::save_as(path, identity, pairs)`：空路径或含控制字符 → `Invalid save path`；在目标父目录创建 `s-*.jsonl` 临时文件（`tempfile_in(parent)`，父目录必须已存在）；id 取临时文件 stem；写入 meta（`version: 1`、`id`、当前目录 `cwd`、endpoint、model、`created`）与全部 pair 后 `sync_all`；最后 `persist_noclobber(target)` 原子发布。目标已存在 → `Save destination already exists`（既有文件逐字节不变）；其它发布失败 → `Save failed`。
5. `Session::resume(id)` 先判断参数是否是合法的 16 位标准会话 ID：是则走原 `load(id)`（从 `~/.rcc/sessions/` 读取）；否则按路径调用 `load_path(id)`。`--resume [ID|PATH]`、`/resume [ID|PATH]` 与 `rcc --resume [ID|PATH]` 均接受快照路径。
6. `load_path`：路径非空且无控制字符；`symlink_metadata` 必须是普通文件、非链接、大小不超过既有 `MAX`；先锁侧车再读文件。meta 校验沿用 `load_from`：`meta.id` 合法、`version == 1`、`meta.cwd` 等于当前目录、至少一个 pair；路径加载不要求文件名与 `meta.id` 相同（快照可叫 `backup note.jsonl` 等任意名字）。
7. 侧车锁路径由 `lock_path_for` 决定：文件名是 `s-<16 位合法 id>.jsonl` 时用同目录同名 `.lock`（与标准会话一致）；其它名字一律 `<path>.lock`。锁由 `Log::lock_file` 以 `try_lock` 获取，已被占用时返回 `Session busy`。
8. `Log` 新增 `path: PathBuf`，`record` 通过 `open_path(&self.path, true)` 追加到实际加载的文件。因此 `--resume backup.jsonl` 继续对话时追加写回 `backup.jsonl`，原会话日志不被修改；外部修改检测与不完整尾行修复同样作用于快照路径。
9. `/resume PATH` 若与当前日志是同一文件（`same_file` 用 `canonicalize` 比较）或同一 id，输出 `Current session; no file access` 且不重新加载；成功切换输出 `Resumed: {id} (no file access)` 并清空 scope 与 denials；`candidate` 继续校验 endpoint/model 与当前选择一致。
10. 快照位于 `~/.rcc/sessions/` 之外，`/sessions` 不列出、`sessions prune` 不扫描也不删除；快照由用户自行管理。帮助文本更新 `--resume [ID|PATH]` 与 `/resume`、`/save` 说明。
11. 版本升至 `0.3.50`；不新增环境变量或配置项。

## 三、实测事实

| 场景 | 结果 |
|---|---|
| `cargo fmt --check` / `cargo clippy --locked --all-targets -- -D warnings` / `cargo test --locked` | 全部通过；Rust 146 个单测 + 11 个离线集成（0.3.49 为 145 + 11） |
| 专项会话 Python 套件 | `python -m unittest discover -s tests -p 'session.py' -q` → `Ran 55 tests ... OK`（0.3.49 为 50 项，新增 5 项） |
| `python scripts/verify.py` | `VERIFY_EXIT=0`；Python 12 个文件 248 项，Debug 与 Release 两轮均 `Ran 248 tests ... OK`（34.615s / 32.371s） |
| `python scripts/coverage.py` | 门禁通过：`COVERAGE_EXIT=0`，`10542/11310 lines; required 85.0%`（93.21%；0.3.49 为 10337/11101 = 93.12%）；本轮 Python 38.889s |
| Release | `rcc --version` 输出 `rcc 0.3.50`；`target/release/rcc.exe` 10,785,280 字节（10.28 MiB；0.3.49 为 10,822,144 字节） |
| `python scripts/third_party.py --check` | `THIRD-PARTY.md` 头行同步为 `rcc 0.3.50`；196 crates / 196 with text / 0 without text / 113 text blocks / 0 undetermined licenses |
| e2e `test_save_snapshot_to_alternative_path_and_resume` | `/save backup note.jsonl` 成功行写到 stdout，快照 3 行（meta+2 pair），meta id 等于输出中的 `s-…`，`os.path.samefile(meta.cwd, root)`；`--resume 'backup note.jsonl'` 继续 third 后快照 4 行、原日志仍 3 行、messages 5 项；新 chat `/resume backup note.jsonl` 后 `/history` 有 `1: first` 与 `3: third`；`rcc sessions` 不含快照 id |
| e2e `test_save_snapshot_refuses_overwrite_no_save_and_empty` | 恢复快照后再次 `/save backup.jsonl` → stderr `Save destination already exists`，文件字节不变；`--no-save` 下 `/save x.jsonl` → `Saving is disabled by --no-save` 且不创建；空会话 `/save empty.jsonl` → `No pairs to save`；`/save missing/note.jsonl` → `Save failed` 且不创建父目录 |
| e2e `test_save_snapshot_rescues_degraded_session` | 把 `~/.rcc/sessions` 换成普通文件阻塞保存后聊天，stderr 仅一次 `session save failed`，`/save rescue.jsonl` 成功写出 3 行快照且阻塞物未变；`--resume rescue.jsonl` 继续 third 后快照 4 行、messages 5 项 |
| e2e `test_save_snapshot_rescues_externally_changed_session` | 外部改动标准日志后 `/save rescue.jsonl` 成功写出 2 对、stderr 含 `session save failed` 不含 `save failed again`，原日志仍含外部追加的 `{}`；恢复快照继续 third 后快照 4 行、messages 5 项 |
| e2e `test_save_snapshot_path_lock_is_busy` | 另一进程 `--resume backup.jsonl` 持锁期间，再执行 `--resume backup.jsonl` 退出码 2 且 stderr 含 `busy` |

## 四、为什么不是别的做法

- **另存做成独立快照，而不是让 `/save` 改目标**：无参数 `/save` 的语义是重试标准日志，保持向后兼容；`/save PATH` 明确是一次性的快照写出，两者互不影响，降级会话也能靠它把内存中的 pair 救到任意可写位置。
- **同目录临时文件 + `sync_all` + `persist_noclobber`，而不是直接 `File::create`**：同目录重命名保证发布原子、失败不留半截文件；`persist_noclobber` 在目标已存在时失败，杜绝静默覆盖；先 `sync_all` 让数据在改名发布前落到磁盘。
- **快照 id 取临时文件 stem 并原样写入 meta**：不需要用户提供合法会话名，任意文件名（含空格）都能生成合法 `s-<16>` id 并在输出中显示；同时 `meta.id` 通过既有 `valid` 校验，和标准会话共享同一套格式约束。
- **恢复后继续追加到快照本身，而不是另建新日志或写回原日志**：用户对快照的预期是“这份文件就是当前会话”，继续对话就应写在这份文件里；原日志不动，避免同一段对话出现两个都在增长的分叉副本。
- **路径恢复要求 `meta.cwd` 与当前目录一致、不要求文件名等于 id**：快照是从某个项目的会话另存出来的，回到同一项目恢复才安全；不要求文件名等于 id 才能支持任意用户文件名。
- **侧车锁复用标准会话规则，非标准名用 `<path>.lock`**：防止两个 rcc 同时写同一快照；标准 `s-<id>.jsonl` 快照沿用 `<id>.lock`，行为与普通会话一致，其它文件名不会与标准会话锁冲突。
- **快照不进 `/sessions` 也不参与 prune**：列表和清理只面向 `~/.rcc/sessions/` 里的标准日志；快照是用户放在任意位置的显式文件，rcc 不主动删除用户文件。
- **`--no-save` 下同样拒绝 `/save PATH`**：该开关表示本次会话不写任何磁盘日志，显式另存也不应绕过。

## 五、实现位置（符号名为准）

| 文件 | 内容 |
|---|---|
| `src/session.rs:84` | `Log` 新增 `path: PathBuf`；`Log::record`（:143）用 `self.path` 打开并追加，保留外部修改检测与尾行修复 |
| `src/session.rs:254` | `lock_path_for`：标准 `s-<16 位 id>.jsonl` 用 `.lock` 替换扩展名，其它路径追加 `.lock` |
| `src/session.rs:293` | `load_path`：路径校验（非空、无控制字符、普通文件非链接、大小上限），锁侧车后调用 `load_from` |
| `src/session.rs:306` | `load_from`：meta 校验与 pair 读取；`Log` 记录实际 `path`（:351） |
| `src/session.rs:578` | `pub fn save_as(path: &str, identity: (&str, &str), pairs: &[Pair]) -> Result<String>`：临时文件、meta+pairs、`sync_all`、`persist_noclobber` |
| `src/session.rs:635` | `Session::resume`：合法标准 id 走 `load(id)`，否则 `load_path(id)` |
| `src/session.rs:649` | `Session::path()` 与 `Session::saved_identity()`（:652） |
| `src/repl.rs:12` | `HELP` 更新为 `/resume [ID|PATH]` 与 `/save [PATH]` |
| `src/repl.rs:129` | `same_file`：`canonicalize` 比较当前会话文件与参数 |
| `src/repl.rs:642` | `/resume [ID|PATH]`：同 id/同文件提示 `Current session; no file access`，成功切换清空 scope 与 denials |
| `src/repl.rs:669` | `/save` 无参数：保持降级重试；`:679` 起为 `/save PATH`：`--no-save`/空路径/空会话/身份检查、调用 `save_as`、stdout 成功行 |
| `src/main.rs:445` | `USAGE` 更新 `--resume [ID|PATH]`、`rcc --resume [ID|PATH]` 与快照说明（:448） |
| `tests/session.py:383` | `test_save_snapshot_to_alternative_path_and_resume`、`:415` `test_save_snapshot_refuses_overwrite_no_save_and_empty`、`:438` `test_save_snapshot_rescues_degraded_session`、`:454` `test_save_snapshot_rescues_externally_changed_session`、`:483` `test_save_snapshot_path_lock_is_busy` |
| `Cargo.toml` / `Cargo.lock` | 版本 `0.3.49` → `0.3.50`；`THIRD-PARTY.md` 头行同步 |

## 六、验收条件

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 通过；单测 146、离线集成 11。
- `/save PATH` 在普通会话与降级会话中都能写出包含全部 pair 的快照；快照含合法 meta（id/version/cwd/endpoint/model/created）；成功行写到 stdout 并给出 `rcc --resume PATH` 提示。
- `/save PATH` 拒绝覆盖既有文件（字节不变）、拒绝 `--no-save`、空路径、空会话与不存在的父目录；失败不留快照文件。
- `--resume PATH`、`rcc --resume PATH` 与 `/resume PATH` 能加载快照并继续追加到该文件，原会话日志不被修改；快照不出现在 `rcc sessions` 中。
- 同一快照被另一 rcc 持锁时，第二个 `--resume PATH` 报 busy 并退出 2；`/resume` 指向当前文件时提示无需访问文件。
- `python scripts/verify.py` 退出 0：12 个文件 248 项，Debug 与 Release 两轮通过；`python scripts/coverage.py` 通过 85% 门禁，本批 10542/11310 = 93.21%。
- Release `rcc --version` 为 `rcc 0.3.50`；`THIRD-PARTY.md` 头行已同步且 `--check` 通过。

## 七、已知边界

- 快照是明文 JSONL，不加密；`/save PATH` 会把当前会话写入进程有权限写的任意路径，`--resume PATH` 也会读取用户给出的任意本地快照路径，边界与 `/export`、会话日志的本地明文存储一致。
- `PATH` 为相对路径时按进程当前目录解析；父目录必须已存在，rcc 不会自动创建目录。
- 快照不进入 `~/.rcc/sessions/`，不被 `/sessions` 列出、不被 `sessions prune` 清理，也没有自动过期；需要用户自行管理文件与 `.lock` 侧车。
- 快照的 `meta.cwd` 必须与恢复时的当前目录一致，跨目录恢复会被拒绝（`meta.id`/版本/pair 校验同样适用）。
- 侧车锁只协调协作的 rcc 进程，不阻止外部非协作进程并发改写快照；`persist_noclobber` 只保证创建瞬间不覆盖，发布后文件可被外部替换。
- `save_as` 只对临时文件 `sync_all` 后改名，未对父目录句柄做同步；真实掉电后改名持久性未验证（与 FS-01 既有边界一致）。
- 快照加载与标准会话共用大小上限、pair 上限与尾行修复逻辑；超过上限或非普通文件/链接会被拒绝。
- 仅在 Windows 11 x86_64 MSVC 本地实测；其他平台执行同一份 Rust 单测与跨平台 Python 套件，本机未原生运行 Unix。
