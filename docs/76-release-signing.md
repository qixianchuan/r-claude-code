# 76 · 发布签名（minisign）

2027-01-01 · REL-02 签名准备：发布物改用 minisign（Ed25519 detached 签名）。本轮只落地密钥、签名脚本与校验约定；打包与上传等 `0.3.36` 落地后再做。

## 一、用途与密钥位置

| 项 | 位置 | 是否入库 |
|---|---|---|
| 私钥 | `%USERPROFILE%\.rcc\signing\rcc-minisign.key` | 否，绝不入库（`.gitignore` 已挡 `*.key`、`*.minisig`） |
| 公钥（当前） | `release/minisign.pub`，key ID `F454117E6B6C8E1A` | 是，且随 ZIP 一起分发（包内路径同为 `release/minisign.pub`） |
| 签名产物 | `target/dist/rcc-<版本>-windows-x64.zip.minisig` 与其 `.sha256.minisig` | 否（`/target/` 已忽略），随发行附件上传 |

- 签名对象是 ZIP 与其 `.sha256` 两个文件，不做归档内签名：先验签再解压，验签失败即可丢弃，不必先落盘解包。
- 私钥目录已收紧 ACL：去掉继承，只保留当前用户 `(OI)(CI)(F)`，同机其他账户不可读。
- 公钥文件内容就是 minisign 公钥（`untrusted comment` + base64），用户可直接用官方 `minisign` 校验。
- `scripts/package.py` 的根文件清单已包含 `release/minisign.pub`，解压后包内就有同一份公钥，可按包内副本离线比对或校验其它已下载文件。注意**不能用包内的公钥验证这个包本身**：包与公钥同源，那样是循环论证。包本身的签名仍要用从仓库或发行页取到的公钥（先核对 key ID `F454117E6B6C8E1A`）来验，包内副本只作离线便利与留档。

## 二、本机工具可用性（实测事实）

- `cargo install minisign` **装不上**：crates.io 的 `minisign 0.11.0` 是库 crate，没有二进制，cargo 报 `there is nothing to install ... because it has no binaries`；镜像里也没有 `minisign-cli`（`could not find minisign-cli`）。
- GitHub Releases 直连下载官方 Windows 二进制失败（`curl: (56) Recv failure: Connection was reset`）。
- 等价离线方案：`cargo install rsign2` → `rsign 0.7.0`（纯 Rust，构建在 `minisign 0.11.0` 库之上，Ed25519 模式输出 minisign 格式密钥与签名）。本文件的命令与 `scripts/sign_release.py` 都以它跑通。
- 两个 rsign 注意点：生成必须加 `-E`（默认是 SLH-DSA，不是 minisign 兼容的 Ed25519）；签名时**不能**再加 `-E`（与 `-s` 互斥，算法已写在私钥文件里）。
- **已人工核对**：本机用官方 minisign **2.0.1**（官方 release 包解压到临时目录运行，未装系统级、未改 `PATH`）完成 `minisign -V` 交叉验证，两条签名均通过，命令与输出见第 2.1 节。

### 2.1 交叉验证（官方 minisign ↔ rsign，已执行）

2027-01-01 在本机补做，结论：**互通**，不需要改用官方工具重签。

- 工具：官方 C 实现 minisign **2.0.1**，取自 `jedisct1/minisign` 的 release `minisign-2.0.1-win64.zip`（`x86_64/minisign.exe`）。**未装系统级、未改 `PATH`、未提权**：ZIP 解压到 `%TEMP%\minisign-2.0.1\` 后以绝对路径调用，用完即弃。
- 安装路径尝试记录（供复现）：`winget install minisign` 报包名不存在（实际 ID 为 `jedisct1.minisign` / `aead.minisign`）；`winget install jedisct1.minisign` 在下载阶段失败（`InternetOpenUrl() failed. 0x80072efd`）；`choco` 与 `scoop` 本机均未安装。故改用官方 release 二进制直接解压运行。

```text
> minisign.exe -V -p release\minisign.pub -m target\dist\rcc-0.3.36-windows-x64.zip -x target\dist\rcc-0.3.36-windows-x64.zip.minisig
Signature and comment signature verified
Trusted comment: timestamp:1798775508	file:rcc-0.3.36-windows-x64.zip	prehashed

> minisign.exe -V -p release\minisign.pub -m target\dist\rcc-0.3.36-windows-x64.zip.sha256 -x target\dist\rcc-0.3.36-windows-x64.zip.sha256.minisig
Signature and comment signature verified
Trusted comment: timestamp:1798775509	file:rcc-0.3.36-windows-x64.zip.sha256	prehashed
```

两条均以退出码 0 结束，出现 `Signature and comment signature verified`，按判定口径即**互通**：`rsign 0.7.0` 生成的 minisign 格式签名可被官方 minisign 2.0.1 验证，签名工具与密钥无需更换。反向（官方 minisign 签名由 `rsign verify` 校验）本轮未做，仍为可选项。

附带核对：`.sha256` 内声明的 `9377c9be0596dbf6e8691a8b93b03f738b7f8b34d1545ddc0d98d1cf1f8d6c32` 与 `Get-FileHash -Algorithm SHA256` 对 ZIP 的实算值逐字符一致，即校验和文件与包体对得上。

## 三、命令

生成密钥对（已执行，重跑会覆盖，需 `-f`；公钥入库、私钥留本地）：

```text
rsign generate -E -W -p release/minisign.pub -s %USERPROFILE%\.rcc\signing\rcc-minisign.key -c "rcc release signing key"
```

签名（读 `Cargo.toml` 版本，签 `target/dist` 下同版本 ZIP 与 `.sha256`，签完立即回验）：

```text
python scripts/sign_release.py
```

用户侧校验（在下载目录，公钥随发行附件或从仓库 `release/minisign.pub` 取；ZIP 解压后也有一份同内容副本 `release/minisign.pub`，可离线取用，但包本体要用外部核过 key ID 的公钥来验）：

```text
minisign -V -p minisign.pub -m rcc-0.3.36-windows-x64.zip -x rcc-0.3.36-windows-x64.zip.minisig
sha256sum -c rcc-0.3.36-windows-x64.zip.sha256
```

Windows 无 `sha256sum` 时用 `Get-FileHash rcc-0.3.36-windows-x64.zip -Algorithm SHA256` 与 `.sha256` 内的值比对。

签名文件里的 trusted comment 只记裸文件名（`file:rcc-0.3.36-windows-x64.zip`），不含本机路径——`sign_release.py` 在 `target/dist` 内以相对名调用工具就是为了这一点。

## 四、轮换与吊销

- 触发条件：私钥泄露或丢失、例行轮换（建议一年一次）、算法或工具升级。
- 步骤：
  1. 生成新钥，公钥按 `release/minisign-<新 key ID>.pub` 入库，当前钥同时更新 `release/minisign.pub`；
  2. 旧公钥文件**保留**，历史版本仍需能验；
  3. 在发行说明里写明「本版用 key ID `<新>`，`<日期>` 之前的版本用 `<旧>`」；
  4. 同步更新 `scripts/sign_release.py` 的默认私钥路径与本文件的表格。
- 吊销：minisign 没有在线吊销，泄露只能靠「换钥 + 公告 + 旧钥签名的版本标记为不可信」。私钥丢失不可补签，已发布版本只能靠旧公钥继续验证既有签名。
- 签名本身不防篡改发布页：公钥从仓库取、与发行页的公钥对得上，才说明没被换钥。

## 五、上传与自动化边界

- GitHub：本机没有 gh（不在 PATH，也没有 `%APPDATA%\GitHub CLI\hosts.yml`），`gh auth status` 无法执行；`GH_TOKEN` / `GITHUB_TOKEN` 均未设置。因此**不能自动创建 Release 或上传附件**，需要人工：
  1. 网页新建 Release（tag 与 `Cargo.toml` 版本一致）；
  2. 上传 `rcc-<版本>-windows-x64.zip`、`rcc-<版本>-windows-x64.zip.sha256`、两个 `.minisig`、`minisign.pub`；
  3. 正文粘贴该版本校验和与 key ID。
  若以后要自动化，需先在本机安装 gh 并 `gh auth login`（或提供 `GH_TOKEN`），届时 `gh release create ... --attach` 即可。
- Gitee：无 API 凭证（`GITEE_TOKEN` / `GITEE_ACCESS_TOKEN` 均未设置），同样只能人工上传附件；发布页附件与 GitHub 保持同一批文件与同一校验和。

## 六、待办

- [x] **已完成**：官方 minisign **2.0.1**（官方 release 解压到临时目录运行，未装系统级、未改 `PATH`）交叉验证通过——`rcc-0.3.36-windows-x64.zip` 与其 `.sha256` 两条签名均输出 `Signature and comment signature verified`、退出码 0，且 `.sha256` 声明值与 ZIP 实算哈希一致；命令与输出见 2.1 节。
- [ ] `0.3.36` 打包后执行 `scripts/sign_release.py`，按第五节上传两个签名与公钥。
- [x] `release/minisign.pub` 已加入 `scripts/package.py` 的根文件清单，随 ZIP 分发（包内路径 `release/minisign.pub`）；包本身的验签仍用外部取到的同一把公钥，见第一节。
