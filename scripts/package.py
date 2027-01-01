"""Build the Windows candidate, verify its archive and smoke test a fresh extraction."""
from pathlib import Path
import hashlib
import os
import platform
import re
import subprocess
import tempfile
import tomllib
import zipfile
import sys

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

root=Path(__file__).resolve().parents[1]
os.chdir(root)
if os.name!='nt' or platform.machine().lower() not in ('x86_64','amd64'):
    raise SystemExit('Windows x64 required')
version=tomllib.loads(Path('Cargo.toml').read_text(encoding='utf8'))['package']['version']
target='x86_64-pc-windows-msvc'
subprocess.run(['cargo','build','--locked','--release','--target',target],check=True)
binary=Path(os.environ.get('CARGO_TARGET_DIR','target'))/target/'release/rcc.exe'
folder=root/'target/dist'
folder.mkdir(parents=True,exist_ok=True)
archive=folder/f'rcc-{version}-windows-x64.zip'
with tempfile.TemporaryDirectory(dir=folder) as temp:
    tmp=Path(temp)/archive.name
    # Stable ordering, UTF-8 relative names and a fixed timestamp for identical build inputs.
    # A local scratch script or review note must not silently enter a distribution.
    tracked=subprocess.check_output(['git','ls-files','-z','--','docs','src','tests','scripts','skills','examples']).decode('utf8')
    sources=[Path(s) for s in tracked.split('\0') if s.endswith(('.md','.rs','.py')) or s=='examples/mcp-memory.json']
    # Root files the READMEs link to: a missing license or translated README fails the link check below.
    # release/minisign.pub travels with the archive so the signature can be checked offline.
    roots=[Path(name) for name in ('README.md','README.en.md','LICENSE-MIT','LICENSE-APACHE','THIRD-PARTY.md','release/minisign.pub','Cargo.toml','Cargo.lock')]
    files=[binary,*roots,*sorted(sources,key=Path.as_posix)]
    with zipfile.ZipFile(tmp,'w') as z:
        for file in files:
            if not file.is_file() or file.is_symlink():
                raise SystemExit('Invalid package input')
            info=zipfile.ZipInfo('rcc.exe' if file==binary else file.as_posix())
            info.create_system=0
            info.external_attr=0x20
            z.writestr(info,file.read_bytes(),compress_type=zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(tmp) as z:
        if z.testzip() is not None:
            raise SystemExit('Archive verification failed')
        z.extractall(temp)
    for md in Path(temp).rglob('*.md'):
        # In-page anchors point at the same document, not at a packaged file.
        for link in re.findall(r'\]\((?!https?:|#)([^)]+)\)',md.read_text(encoding='utf8')):
            destination=(md.parent/link).resolve()
            if not destination.is_relative_to(Path(temp).resolve()) or not destination.is_file():
                raise SystemExit(f'Broken archive link: {link}')
    exe=Path(temp)/'rcc.exe'
    for args,expected in [(['--version'],'rcc '+version),(['demo'],'蓝色'),(['--help'],'Usage:'),(['mcp','list'],'demo.count'),
                          (['skills','builtin:rust-review'],'builtin:rust-review')]:
        out=subprocess.check_output([exe,*args],cwd=temp,timeout=10,env=dict(os.environ,LOCALAPPDATA=temp,HOME=temp)).decode().strip()
        if not out.startswith(expected):
            raise SystemExit('Smoke check failed')
    tmp.replace(archive)
digest=hashlib.sha256(archive.read_bytes()).hexdigest()
archive.with_suffix('.zip.sha256').write_text(f'{digest}  {archive.name}\n',encoding='ascii')
print(archive,archive.stat().st_size,digest)
