"""Regenerate THIRD-PARTY.md from Cargo.lock, the Cargo registry and the license files it ships."""
from collections import Counter
from pathlib import Path
import hashlib
import json
import os
import re
import sys
import tarfile
import tomllib

root=Path(__file__).resolve().parents[1]
os.chdir(root)
cargo_home=Path(os.environ.get('CARGO_HOME') or Path.home()/'.cargo')
sources=sorted(p for p in (cargo_home/'registry/src').glob('*') if p.is_dir())
caches=sorted(p for p in (cargo_home/'registry/cache').glob('*') if p.is_dir())
# Files crates ship next to their manifest to carry the license text itself.
text_file=re.compile(r'^(licen[cs]e|copying|unlicense|notice)',re.I)

# Crates whose publish carries no licence text take theirs from the vendored
# licenses/ sidecar; manifest.json records where each text came from and pins
# its SHA-256 so a drifted file can never reach THIRD-PARTY.md.
vendored_root=root/'licenses'
vendored_file=vendored_root/'manifest.json'
if not vendored_file.is_file():
    raise SystemExit('licenses/manifest.json is missing; vendored licence texts cannot be verified')
vendored=json.loads(vendored_file.read_text(encoding='utf8'))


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


def license_files(name,version):
    """Top-level license-like files of the crate; None when no local source exists."""
    for folder in sources:
        crate=folder/f'{name}-{version}'
        if crate.is_dir():
            return [(file.name,file.read_bytes()) for file in sorted(crate.iterdir())
                    if file.is_file() and not file.is_symlink() and text_file.match(file.name)]
    for folder in caches:
        archive=folder/f'{name}-{version}.crate'
        if archive.is_file():
            prefix=f'{name}-{version}/'
            found=[]
            with tarfile.open(archive,'r:gz') as tar:
                for member in tar.getmembers():
                    if not member.isfile() or not member.name.startswith(prefix):
                        continue
                    inner=member.name[len(prefix):]
                    if '/' in inner or not text_file.match(inner):
                        continue
                    handle=tar.extractfile(member)
                    if handle:
                        found.append((inner,handle.read()))
            return sorted(found)
    return None


def load_vendored(key,entry,license):
    """Vendored licence files, checked byte for byte against manifest.json."""
    declared=(entry.get('license') or '').strip()
    if declared!=license.strip():
        raise SystemExit(f'Vendored licence mismatch for {key}: manifest.json says {declared!r}, Cargo.toml says {license.strip()!r}')
    loaded=[]
    for spec in entry['files']:
        fname=spec['file']
        path=vendored_root/key/fname
        if path.is_symlink() or not path.is_file():
            raise SystemExit(f'Vendored licence file missing: {key}/{fname}')
        data=normalise(path.read_bytes()).encode('utf8')
        digest=hashlib.sha256(data).hexdigest()
        if digest!=spec['sha256'] or len(data)!=spec['bytes']:
            raise SystemExit(f'Vendored licence text does not match manifest.json: {key}/{fname}')
        loaded.append((fname,data))
    return loaded


def normalise(data):
    # Line endings must not depend on how the crate was extracted.
    try:
        text=data.decode('utf8')
    except UnicodeDecodeError:
        text=data.decode('latin-1')
    return text.replace('\r\n','\n').replace('\r','\n').strip('\n')+'\n'


packages=tomllib.loads(Path('Cargo.lock').read_text(encoding='utf8'))['package']
rows=[]
unknown=[]
missing=[]
used=set()
blocks={}
for package in sorted(packages,key=lambda p:(p['name'],p['version'])):
    if package.get('source') is None:
        continue
    name,version=package['name'],package['version']
    meta=manifest(name,version)
    license=(meta or {}).get('license')
    if not isinstance(license,str) or not license.strip():
        # Missing metadata is reported, never guessed: a human has to confirm these.
        license='未确定'
        unknown.append((name,version,'Cargo.toml 缺少 license 字段' if meta else '本机 registry 无该 crate 的 manifest'))
    files=license_files(name,version)
    sidecar=False
    if not files:
        key=f'{name}-{version}'
        if key in vendored:
            files=load_vendored(key,vendored[key],license)
            used.add(key)
            sidecar=True
        elif files is None:
            missing.append((name,version,license,'本机 registry 既无解包目录也无 .crate'))
            files=[]
        else:
            missing.append((name,version,license,'crate 内没有 LICENSE / COPYING / NOTICE 类文件'))
    digests=[]
    for file,data in files:
        text=normalise(data)
        digest=hashlib.sha256(text.encode('utf8')).hexdigest()
        blocks[digest]=text
        digests.append(digest)
    rows.append((name,version,license.strip(),sorted(set(digests)),[file for file,_ in files],sidecar))

# Every vendored entry must still be needed: a stale sidecar means the
# lockfile moved on and the manifest needs pruning before regenerating.
stale=sorted(set(vendored)-used)
if stale:
    raise SystemExit('Stale vendored licence entries no longer covered by Cargo.lock: '+', '.join(stale))

# Stable ids so the manifest and the appendix can be read without diffing text.
ids={digest:f'L{index:03d}' for index,digest in enumerate(sorted(blocks),1)}
uses=Counter(digest for *_,digests,_files,_sidecar in rows for digest in digests)
counts=Counter(license for _,_,license,_,_,_ in rows)
meta=tomllib.loads(Path('Cargo.toml').read_text(encoding='utf8'))['package']
covered=sum(1 for *_,digests,_files,_sidecar in rows if digests)
lines=[
    '# 第三方许可证声明 / Third-Party Notices',
    '',
    f'`{meta["name"]} {meta["version"]}` 自身的许可证为 `{meta["license"]}`（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）。',
    '本文件只覆盖 `Cargo.lock` 里来自 crates.io 的第三方依赖，由 `scripts/third_party.py` 生成，请勿手工编辑。',
    '',
    '## 生成方式',
    '',
    '- 依据 `Cargo.lock` 固定住解析结果，逐包读取该版本 crate 的 `Cargo.toml`（`license` 字段，SPDX 表达式）。',
    '- 许可正文取自本机 Cargo registry 里该 crate 根目录的 `LICENSE*` / `LICENCE*` / `COPYING*` / `UNLICENSE*` / `NOTICE*` 文件：优先解包目录 `registry/src`，未解包时读 `registry/cache` 的 `.crate`（同一份字节）。',
    '- 正文按内容 SHA-256 去重并编号（`L001` 起），换行统一为 LF，只保留文件名不保留路径；按编号与 crate 名排序，不含时间戳，同一 `Cargo.lock` 与同一 registry 重跑字节一致。',
    '- 找不到正文的 crate 只列清单，不代填：见「需人工复核」。',
    '- 上游发布物不带许可文件的 crate 由仓库 `licenses/` 旁车目录补齐：`manifest.json` 记录每份文本的来源与 SHA-256，脚本逐份校验一致后才收录，任何不一致都会拒绝生成。',
    '- 复现：先 `cargo fetch --locked`（把 `Cargo.lock` 中所有目标平台的 crate 取到 registry），再 `python scripts/third_party.py`。',
    '- 提交或发布前可用 `python scripts/third_party.py --check` 只读校验本文件与当前 `Cargo.lock`、registry、旁车一致。',
    '',
    '## 汇总',
    '',
    f'- 第三方 crate 数量：{len(rows)}',
    f'- 许可证表达式种类：{len(counts)}',
    f'- 未确定许可证、需人工复核的 crate 数量：{len(unknown)}',
    f'- 已收录许可正文的 crate 数量：{covered}',
    f'- 旁车收录（发布物不带许可文件）的 crate 数量：{sum(1 for row in rows if row[5])}',
    f'- 缺失许可正文的 crate 数量：{len(missing)}',
    f'- 去重后的正文块数量：{len(blocks)}',
    '',
    '|许可证表达式|crate 数|',
    '|---|---|',
]
lines.extend(f'|`{license}`|{count}|' for license,count in sorted(counts.items(),key=lambda item:(-item[1],item[0])))
lines.extend(['','## 明细','','|crate|版本|许可证|许可文件|正文|','|---|---|---|---|---|'])
lines.extend(f'|`{name}`|`{version}`|`{license}`|{", ".join(f"`{file}`" for file in files) or "—"}|'
             f'{", ".join(ids[digest] for digest in digests) or "—"}|'
             for name,version,license,digests,files,_sidecar in rows)
sidecar_rows=[row for row in rows if row[5]]
if sidecar_rows:
    lines.extend(['','## 旁车收录','',
                  '下列 crate 的发布物不带许可文件，正文由仓库 `licenses/` 目录提供，来源与 SHA-256 记录在 `licenses/manifest.json`：',
                  '','|crate|版本|许可文件|正文|','|---|---|---|---|'])
    lines.extend(f'|`{name}`|`{version}`|{", ".join(f"`{file}`" for file in files)}|{", ".join(ids[digest] for digest in digests)}|'
                 for name,version,_license,digests,files,_sidecar in sidecar_rows)
lines.extend(['','## 正文索引','','|编号|字节|SHA-256|引用 crate 数|','|---|---|---|---|'])
lines.extend(f'|{ids[digest]}|{len(blocks[digest].encode("utf8"))}|`{digest}`|{uses[digest]}|' for digest in sorted(blocks))
lines.extend(['','## 许可正文',''])
for digest in sorted(blocks):
    lines.extend([f'#### {ids[digest]}', '', f'````text', blocks[digest].rstrip('\n'), '````', ''])
lines.extend(['## 需人工复核',''])
if unknown or missing:
    lines.extend(['下列 crate 缺少可确认的许可证或正文，未经补齐不得视为已声明：','','|crate|版本|许可证|说明|','|---|---|---|---|'])
    lines.extend(f'|`{name}`|`{version}`|`{license}`|{reason}|' for name,version,license,reason in unknown)
    lines.extend(f'|`{name}`|`{version}`|`{license}`|{reason}|' for name,version,license,reason in sorted(missing))
else:
    lines.append('无：`Cargo.lock` 中全部第三方 crate 的许可证与正文均已收录（registry 附带或 `licenses/` 旁车补齐）。')
todo_main=('- 上文「需人工复核」中的 crate 需要人工补齐许可正文或版权行；取证后补入 `licenses/` 旁车（更新 `manifest.json`）并重跑本脚本。'
           if unknown or missing else
           '- `Cargo.lock` 中全部第三方 crate 的许可正文均已收录；发布物不带许可文件的 crate 由 `licenses/` 旁车补齐，取证记录见 `licenses/manifest.json`。')
lines.extend([
    '',
    '## 待办',
    '',
    todo_main,
    '- 依赖变化时同步维护 `licenses/` 旁车：不再被 `Cargo.lock` 覆盖的条目、与 `Cargo.toml` 许可证表达式不一致的条目都会让脚本拒绝生成。',
    '',
])
content='\n'.join(lines)
if '--check' in sys.argv[1:]:
    current=Path('THIRD-PARTY.md').read_text(encoding='utf8') if Path('THIRD-PARTY.md').is_file() else None
    if current!=content:
        raise SystemExit('THIRD-PARTY.md is out of date; regenerate it with: python scripts/third_party.py')
    verdict='check OK'
else:
    Path('THIRD-PARTY.md').write_text(content,encoding='utf8',newline='\n')
    verdict='written'
print(f'THIRD-PARTY.md {verdict}: {len(rows)} crates, {covered} with text, {len(missing)} without text, '
      f'{len(blocks)} text blocks, {len(unknown)} undetermined licenses')
