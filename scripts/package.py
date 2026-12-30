"""Build the Windows candidate, verify its archive and smoke test a fresh extraction."""
from pathlib import Path
import hashlib
import os
import platform
import subprocess
import tempfile
import tomllib
import zipfile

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
    with zipfile.ZipFile(tmp,'w',zipfile.ZIP_DEFLATED) as z:
        z.write(binary,'rcc.exe')
        for file in [Path('README.md'),Path('Cargo.lock'),*sorted(Path('docs').rglob('*.md')),
                     Path('skills/learning-driven-development/SKILL.md'),Path('skills/rust-review/SKILL.md'),
                     Path('skills/rust-review/references/checklist.md')]:
            z.write(file,file.as_posix())
    with zipfile.ZipFile(tmp) as z:
        if z.testzip() is not None:
            raise SystemExit('Archive verification failed')
        z.extractall(temp)
    exe=Path(temp)/'rcc.exe'
    for args,expected in [(['--version'],'rcc '+version),(['demo'],'蓝色'),(['--help'],'Usage:'),
                          (['skills','builtin:rust-review'],'builtin:rust-review')]:
        out=subprocess.check_output([exe,*args],cwd=temp,timeout=10,env=dict(os.environ,LOCALAPPDATA=temp,HOME=temp)).decode().strip()
        if not out.startswith(expected):
            raise SystemExit('Smoke check failed')
    tmp.replace(archive)
digest=hashlib.sha256(archive.read_bytes()).hexdigest()
archive.with_suffix('.zip.sha256').write_text(f'{digest}  {archive.name}\n',encoding='ascii')
print(archive,archive.stat().st_size,digest)
