"""Rust source coverage via rustup component add llvm-tools-preview."""
import json
import math
import os
from pathlib import Path
import subprocess as sp
import tempfile
import sys

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

root = Path(__file__).resolve().parents[1]
os.chdir(root)
host = next(line.split()[1] for line in sp.check_output(['rustc','-Vv'],text=True).splitlines() if line.startswith('host:'))
tools = Path(sp.check_output(['rustc','--print','sysroot'],text=True).strip())/'lib/rustlib'/host/'bin'
target = root/'target/coverage'
target.mkdir(parents=True,exist_ok=True)
threshold=float(os.environ.get('RCC_MIN_LINES','85'))
if not math.isfinite(threshold) or not 0 <= threshold <= 100:
    raise SystemExit('RCC_MIN_LINES must be a percentage from 0 to 100')


def check(summary):
    lines=summary['lines']
    if not lines['count'] or lines['covered']*100 < threshold*lines['count']:
        raise SystemExit(f"Coverage gate failed: {lines['covered']}/{lines['count']} lines; required {threshold}%")
    print(f"Coverage gate passed: {lines['covered']}/{lines['count']} lines; required {threshold}%")


if sys.argv[1:]==['--check-only']:
    check(json.loads((target/'totals.json').read_text(encoding='utf8')))
    sys.exit(0)
if sys.argv[1:]:
    raise SystemExit('Usage: python scripts/coverage.py [--check-only]')
env = dict(os.environ, CARGO_TARGET_DIR=str(target), RCC_TEST_RELEASE='0', RUSTFLAGS='-C instrument-coverage')
with tempfile.TemporaryDirectory(dir=target) as tmp:
    env['LLVM_PROFILE_FILE']=str(Path(tmp)/'%m-%p.profraw')
    raw=sp.check_output(['cargo','test','--locked','--message-format=json','--no-run','-q'],env=env)
    objects=[]
    for line in raw.splitlines():
        item=json.loads(line)
        if item.get('executable') and item['profile']['test']:
            objects.append(item['executable'])
    sp.run(['cargo','test','--locked','-q'],env=env,check=True)
    sp.run(['cargo','build','--locked','-q'],env=env,check=True)
    sp.run([sys.executable,'-m','unittest','discover','-s','tests','-p','*.py','-q'],env=env,check=True)
    if os.environ.get('RCC_COVERAGE_PTY')=='1':
        sp.run([sys.executable,'scripts/pty_smoke.py'],env=env,check=True,timeout=60)
    profile=target/'rcc.profdata'
    sp.run([tools/'llvm-profdata','merge','-sparse',tmp,'-o',profile],check=True)
    binary=target/'debug'/('rcc.exe' if os.name=='nt' else 'rcc')
    args=[binary,'-instr-profile',profile]
    for obj in objects:
        args.extend(['-object',obj])
    args.append('-sources')
    args.extend(sorted((root/'src').rglob('*.rs')))
    sp.run([tools/'llvm-cov','report',*args],check=True)
    sp.run([tools/'llvm-cov','show',*args,'-format=html','-output-dir',target/'html'],check=True)
    summary=json.loads(sp.check_output([tools/'llvm-cov','export','-summary-only',*args]))['data'][0]['totals']
    (target/'totals.json').write_text(json.dumps(summary,indent=2),encoding='utf8')
    check(summary)
