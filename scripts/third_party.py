"""Regenerate THIRD-PARTY.md from Cargo.lock and the local Cargo registry cache."""
from collections import Counter
from pathlib import Path
import os
import tarfile
import tomllib

root=Path(__file__).resolve().parents[1]
os.chdir(root)
cargo_home=Path(os.environ.get('CARGO_HOME') or Path.home()/'.cargo')
sources=sorted(p for p in (cargo_home/'registry/src').glob('*') if p.is_dir())
caches=sorted(p for p in (cargo_home/'registry/cache').glob('*') if p.is_dir())


def manifest(name,version):
    # Prefer the manifest cargo published (normalised) over the untouched .orig copy.
    for folder in sources:
        for file in (folder/f'{name}-{version}/Cargo.toml',folder/f'{name}-{version}/Cargo.toml.orig'):
            if file.is_file():
                return tomllib.loads(file.read_text(encoding='utf8'))['package']
    for folder in caches:
        archive=folder/f'{name}-{version}.crate'
        if archive.is_file():
            with tarfile.open(archive,'r:gz') as tar:
                member=tar.extractfile(f'{name}-{version}/Cargo.toml')
                if member:
                    return tomllib.loads(member.read().decode('utf8'))['package']
    return None


packages=tomllib.loads(Path('Cargo.lock').read_text(encoding='utf8'))['package']
rows=[]
unknown=[]
for package in sorted(packages,key=lambda p:(p['name'],p['version'])):
    if package.get('source') is None:
        continue
    name,version=package['name'],package['version']
    meta=manifest(name,version)
    license=(meta or {}).get('license')
    if isinstance(license,str) and license.strip():
        rows.append((name,version,license.strip()))
    else:
        # Missing metadata is reported, never guessed: a human has to confirm these.
        rows.append((name,version,'未确定'))
        unknown.append((name,version,'Cargo.toml 缺少 license 字段' if meta else '本机 registry 无该 crate 的 manifest'))

counts=Counter(license for _,_,license in rows)
meta=tomllib.loads(Path('Cargo.toml').read_text(encoding='utf8'))['package']
lines=[
    '# 第三方许可证声明 / Third-Party Notices',
    '',
    f'`{meta["name"]} {meta["version"]}` 自身的许可证为 `{meta["license"]}`（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）。',
    '本文件只覆盖 `Cargo.lock` 里来自 crates.io 的第三方依赖，由 `scripts/third_party.py` 生成，请勿手工编辑。',
    '',
    '## 生成方式',
    '',
    '- 依据 `Cargo.lock` 固定住解析结果，逐包读取本机 Cargo registry 中该版本 `Cargo.toml` 的 `license` 字段（SPDX 表达式）。',
    '- 本机未安装 `cargo-about` / `cargo-deny`，因此清单由上述字段确定性拼装：按 crate 名与版本排序，不含时间戳与本机路径，同一 `Cargo.lock` 重跑结果一致。',
    '- 复现：先 `cargo fetch --locked`（把 `Cargo.lock` 中所有目标平台的 crate 取到 registry 缓存），再 `python scripts/third_party.py`。',
    '- 本文件不内嵌各 crate 的完整许可正文与版权行；再分发前仍需 `cargo-about` 生成的全文或人工补齐，见文末待办。',
    '',
    '## 汇总',
    '',
    f'- 第三方 crate 数量：{len(rows)}',
    f'- 许可证表达式种类：{len(counts)}',
    f'- 未确定许可证、需人工复核的 crate 数量：{len(unknown)}',
    '',
    '|许可证表达式|crate 数|',
    '|---|---|',
]
lines.extend(f'|`{license}`|{count}|' for license,count in sorted(counts.items(),key=lambda item:(-item[1],item[0])))
lines.extend(['','## 明细','','|crate|版本|许可证|','|---|---|---|'])
lines.extend(f'|`{name}`|`{version}`|`{license}`|' for name,version,license in rows)
lines.extend(['','## 需人工复核',''])
if unknown:
    lines.extend(['下列 crate 无法从本机 manifest 确定许可证，未经确认不得视为已声明：','','|crate|版本|原因|','|---|---|---|'])
    lines.extend(f'|`{name}`|`{version}`|{reason}|' for name,version,reason in unknown)
else:
    lines.append('无：`Cargo.lock` 中全部第三方 crate 的许可证均已从 manifest 读到。')
lines.extend([
    '',
    '## 待办',
    '',
    '- 完整许可正文与版权行尚未内嵌：需在有网络的环境安装 `cargo-about`（`cargo install cargo-about`）后按 `Cargo.lock` 生成全文，或按上表逐包人工补齐。',
    '- 若后续新增依赖或升级版本，重跑 `scripts/third_party.py` 并复核「需人工复核」一节。',
    '',
])
Path('THIRD-PARTY.md').write_text('\n'.join(lines),encoding='utf8')
print(f'THIRD-PARTY.md: {len(rows)} crates, {len(counts)} license expressions, {len(unknown)} undetermined')
