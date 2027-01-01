"""Shared, fail-fast checks for a checkout with Rust stable and Python 3.12."""
import os
from pathlib import Path
import subprocess
import sys
import unittest

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

root = Path(__file__).resolve().parents[1]
os.chdir(root)
sys.path.insert(0,str(root/'tests'))
counts={p.stem:unittest.defaultTestLoader.loadTestsFromName(p.stem).countTestCases()
        for p in sorted((root/'tests').glob('*.py'))}
print('Python test inventory:',counts,'total:',sum(counts.values()),flush=True)
for args in [
    ['fmt','--check'],
    ['clippy','--locked','--all-targets','--','-D','warnings'],
    ['test','--locked'],
]:
    subprocess.run(['cargo',*args],check=True)
for release in [False,True]:
    args=['cargo','build','--locked']
    if release:
        args.append('--release')
    subprocess.run(args,check=True)
    env=dict(os.environ,RCC_TEST_RELEASE=str(int(release)),RCC_INCLUDE_USAGE='1')
    subprocess.run([sys.executable,'-m','unittest','discover','-s','tests','-p','*.py','-q'],env=env,check=True)
