"""Measure Windows process startup and peak working set with isolated synthetic sessions."""
import ctypes
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time
import sys

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

BIN = Path(__file__).resolve().parents[1]/os.environ.get('CARGO_TARGET_DIR','target')/'release/rcc.exe'


def measure(root, env, args, expected, runs):
    times, peaks = [], []
    for _ in range(runs):
        start = time.perf_counter()
        with subprocess.Popen([BIN,*args],env=env,cwd=root,stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
            out,err = p.communicate(b'/exit\n',timeout=20)
            times.append((time.perf_counter()-start)*1000)
            if p.returncode or expected not in out+err:
                raise RuntimeError((p.returncode,err))
            # PROCESS_MEMORY_COUNTERS: two DWORDs followed by eight SIZE_Ts.
            class Counters(ctypes.Structure):
                _fields_=[('cb',ctypes.c_uint32),('faults',ctypes.c_uint32),('sizes',ctypes.c_size_t*8)]
            info=Counters()
            info.cb=ctypes.sizeof(info)
            if not ctypes.windll.psapi.GetProcessMemoryInfo(ctypes.c_void_p(int(p._handle)),ctypes.byref(info),info.cb):
                raise ctypes.WinError()
            peaks.append(info.sizes[0]/1048576)
    return dict(samples=runs,first_ms=round(times[0],2),median_ms=round(statistics.median(times),2),
                p95_ms=round(sorted(times)[math.ceil(.95*runs)-1],2),median_peak_MiB=round(statistics.median(peaks),2))


def bench():
    if os.name!='nt':
        raise SystemExit('Windows only')
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        env=dict(os.environ,LOCALAPPDATA=tmp,HOME=tmp,RCC_PROVIDER='openai',OPENAI_MODEL='bench')
        folder=root/'.rcc/sessions'
        folder.mkdir(parents=True)
        sid='s-'+'a'*16
        meta=dict(id=sid,version=1,cwd='\\\\?\\'+str(root.resolve()),endpoint='https://api.openai.com/v1/chat/completions',model='bench',created=1)
        pair=dict(question='q',answer='a'*1024,at=1,usage=dict(tokens=0,missing=1))
        path=folder/(sid+'.jsonl')
        path.write_bytes((json.dumps(meta)+'\n'+(json.dumps(pair)+'\n')*12000).encode())
        version=subprocess.check_output([BIN,'--version']).decode().strip()
        print(version)
        import tomllib
        expected=tomllib.loads((Path(__file__).resolve().parents[1]/'Cargo.toml').read_text(encoding='utf8'))['package']['version']
        if version!='rcc '+expected:
            raise SystemExit('Stale binary: build the selected release target before measuring')
        for args,expected,runs in [(['--version'],b'rcc ',20),(['sessions'],b'12000',10),(['--resume',sid],b'Resumed:',10)]:
            print(args[0],measure(root,env,args,expected,runs))
        pair['answer']='a'
        path.write_bytes((json.dumps(meta)+'\n'+(json.dumps(pair)+'\n')*100000).encode())
        print('100000 short pairs',measure(root,env,['--resume',sid],b'Resumed:',10))


if __name__=='__main__':
    bench()
