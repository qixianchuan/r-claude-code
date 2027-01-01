"""Review 17-20. Pin eight boundary mutations; mutate only a disposable project copy."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

root = Path(__file__).resolve().parents[1]
pattern = (r'context.rs:(162:73|204:13: replace > with >=)|session.rs:(241:43|248:12)|'
           r'stream.rs:(70:27: replace > with >=|149:22)|edit.rs:(162:12|167:91: replace > with >=)')
label = sys.argv[1] if len(sys.argv) > 1 else 'current'
if label not in ('baseline','current'):
    raise SystemExit('Use baseline or current')
out = root/'target'/('review-mutants-'+label)
out.mkdir(parents=True,exist_ok=True)
env = dict(os.environ,CARGO_TARGET_DIR=str(root/'target/review-mutants-cache'),CARGO_NET_OFFLINE='true')
with tempfile.TemporaryDirectory(prefix='rcc-mutation-') as tmp:
    work = Path(tmp)
    for f in ('Cargo.toml','Cargo.lock'):
        shutil.copy(root/f,work/f)
    for d in ('src','skills','tests','examples'):
        shutil.copytree(root/d,work/d,ignore=shutil.ignore_patterns('__pycache__'))
    if label=='baseline':
        baseline=subprocess.check_output(['git','ls-tree','-r','--name-only','e0a16f0','--','src'],cwd=root,text=True).splitlines()
        shutil.rmtree(work/'src')
        for path in ['Cargo.toml','Cargo.lock','tests/offline.rs',*baseline]:
            (work/path).parent.mkdir(parents=True,exist_ok=True)
            (work/path).write_bytes(subprocess.check_output(['git','show',f'e0a16f0:{path}'],cwd=root))
    cmd=['cargo','mutants','--no-shuffle','-F',pattern]
    selected=subprocess.check_output(cmd+['--list'],cwd=work,env=env,text=True).splitlines()
    if len(selected)!=8:
        raise SystemExit('Source positions changed; review selectors before running')
    (out/'selection.txt').write_text('\n'.join(selected)+'\n',encoding='utf8')
    print(*selected,sep='\n',flush=True)
    result=subprocess.run(cmd+['--in-place','-o',str(out),'-t','240','--cargo-test-arg=--bin=rcc'],cwd=work,env=env)
    sys.exit(result.returncode)
