"""Rust source coverage via rustup component add llvm-tools-preview."""
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile

root = Path(__file__).resolve().parents[1]
os.chdir(root)
host = next(line.split()[1] for line in sp.check_output(['rustc','-Vv'],text=True).splitlines() if line.startswith('host:'))
tools = Path(sp.check_output(['rustc','--print','sysroot'],text=True).strip())/'lib/rustlib'/host/'bin'
target = root/'target/coverage'
target.mkdir(parents=True,exist_ok=True)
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
    import sys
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
    args.extend(sorted((root/'src').glob('*.rs')))
    sp.run([tools/'llvm-cov','report',*args],check=True)
    sp.run([tools/'llvm-cov','show',*args,'-format=html','-output-dir',target/'html'],check=True)
