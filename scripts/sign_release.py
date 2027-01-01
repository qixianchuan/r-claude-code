"""Sign the release archive and its checksum with minisign (Ed25519, detached .minisig)."""
from pathlib import Path
import os
import shutil
import subprocess
import tomllib
import sys

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

root=Path(__file__).resolve().parents[1]
os.chdir(root)
version=tomllib.loads(Path('Cargo.toml').read_text(encoding='utf8'))['package']['version']
dist=root/'target/dist'
pubkey=root/'release/minisign.pub'
secret=Path(os.environ.get('RCC_MINISIGN_KEY') or Path.home()/'.rcc/signing/rcc-minisign.key')
if not pubkey.is_file():
    raise SystemExit('Public key missing: release/minisign.pub')
if not secret.is_file():
    raise SystemExit(f'Secret key missing: {secret} (it never enters the repository)')
targets=sorted(dist.glob(f'rcc-{version}-*.zip'))+sorted(dist.glob(f'rcc-{version}-*.zip.sha256'))
if not targets:
    raise SystemExit(f'No {version} archive in target/dist; run scripts/package.py first')
minisign=shutil.which('minisign')
rsign=shutil.which('rsign')
# Sign from inside target/dist with bare file names: the trusted comment records the name we pass,
# and a local absolute path must never end up in a published signature.
if minisign:
    sign=lambda name: [minisign,'-S','-s',str(secret),'-m',name,'-x',f'{name}.minisig']
    verify=lambda name: [minisign,'-V','-p',str(pubkey),'-m',name,'-x',f'{name}.minisig']
elif rsign:
    # The keypair is Ed25519 (minisign format), so signing needs no algorithm flag.
    sign=lambda name: [rsign,'sign','-W','-s',str(secret),'-p',str(pubkey),name,'-x',f'{name}.minisig']
    verify=lambda name: [rsign,'verify','-p',str(pubkey),'-x',f'{name}.minisig',name]
else:
    raise SystemExit('Neither minisign nor rsign is on PATH; see docs/76-release-signing.md')
for file in targets:
    Path(f'{file}.minisig').unlink(missing_ok=True)
    subprocess.run(sign(file.name),check=True,cwd=dist)
    subprocess.run(verify(file.name),check=True,cwd=dist)
    print(f'signed {file.name} -> {file.name}.minisig')
print('\nUsers verify the archive with:')
print(f'  minisign -V -p minisign.pub -m {targets[0].name} -x {targets[0].name}.minisig')
