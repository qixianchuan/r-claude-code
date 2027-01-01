"""Same-machine startup / peak-memory comparison against the Java predecessor.

Mirrors the protocol in docs/02-plan.md: one fixed command (`--version`), same cwd,
warm-up runs, N samples, median / P95 / min, peak working set and commit charge.
Standard library only. Every path is a flag so nothing about the Java checkout is
hard-coded; recorded results and caveats live in docs/40-rust-advantage.md.

    python scripts/compare_java.py --java-native D:/.../jcc.exe --jdk D:/.../java.exe --java-jar D:/.../jcc.jar
"""
import argparse
import ctypes
import json
import os
import statistics
import subprocess
import time
from pathlib import Path
import sys

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

ROOT = Path(__file__).resolve().parents[1]
RUST = Path(os.environ.get('CARGO_TARGET_DIR', str(ROOT/'target')))/'release'/('rcc.exe' if os.name=='nt' else 'rcc')
EMPTY = ['cmd','/c','exit','0'] if os.name=='nt' else ['true']


class Counters(ctypes.Structure):
    # PROCESS_MEMORY_COUNTERS: two DWORDs followed by eight SIZE_Ts.
    _fields_=[('cb',ctypes.c_uint32),('faults',ctypes.c_uint32),('sizes',ctypes.c_size_t*8)]
PEAK_WS, PEAK_COMMIT = 0, 7  # PeakWorkingSetSize, PeakPagefileUsage


def run_once(cmd, cwd):
    start=time.perf_counter()
    with subprocess.Popen(cmd,cwd=cwd,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL) as p:
        p.wait()
        info=Counters(); info.cb=ctypes.sizeof(info)
        # Counters stay readable through the handle after the process exits.
        if not ctypes.windll.psapi.GetProcessMemoryInfo(ctypes.c_void_p(int(p._handle)),ctypes.byref(info),info.cb):
            raise RuntimeError('GetProcessMemoryInfo failed')
    return (time.perf_counter()-start)*1000, info.sizes[PEAK_WS], info.sizes[PEAK_COMMIT]


def pct(values, q):
    values=sorted(values)
    return values[min(len(values)-1, max(0, round(q/100*(len(values)-1))))]


def measure(cmd, cwd, runs, warmup):
    out=subprocess.run(cmd,cwd=cwd,capture_output=True,text=True)
    if out.returncode:
        raise SystemExit(f'{cmd}: exit {out.returncode}: {out.stderr}')
    for _ in range(warmup):
        run_once(cmd,cwd)
    samples=[]; ws=[]; commit=[]
    for _ in range(runs):
        ms,w,c=run_once(cmd,cwd)
        samples.append(ms); ws.append(w); commit.append(c)
    return dict(version=out.stdout.strip(), median_ms=statistics.median(samples), p95_ms=pct(samples,95),
                min_ms=min(samples), peak_ws_mb=statistics.median(ws)/1048576,
                peak_commit_mb=statistics.median(commit)/1048576)


def main():
    ap=argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--rust',default=str(RUST))
    ap.add_argument('--java-native'); ap.add_argument('--jdk'); ap.add_argument('--java-jar')
    ap.add_argument('--cwd',default=str(ROOT))
    ap.add_argument('--runs',type=int,default=60); ap.add_argument('--warmup',type=int,default=3)
    ap.add_argument('--json',help='write raw results here')
    a=ap.parse_args()
    # (label, argv, artifact whose size is reported)
    targets=[('rust rcc',[a.rust,'--version'],a.rust)]
    if a.java_native:
        targets.append(('java-native jcc (GraalVM)',[a.java_native,'--version'],a.java_native))
    if a.jdk and a.java_jar:
        targets.append(('java-jar jcc (JDK)',[a.jdk,'-jar',a.java_jar,'--version'],a.java_jar))
    base=[run_once(EMPTY,a.cwd)[0] for _ in range(a.runs)]
    base_med=statistics.median(base)
    print(f'N={a.runs} warm-up={a.warmup}  raw wall time incl. Python spawn overhead; '
          f'baseline empty process = {base_med:.1f} ms\n')
    print(f"{'target':30} {'median':>9} {'p95':>9} {'min':>9} | {'peak WS':>9} {'peak commit':>12} | {'size':>9}")
    print('-'*105)
    print(f"{'(baseline) empty process':30} {base_med:8.1f}ms {pct(base,95):8.1f}ms {min(base):8.1f}ms |")
    results={}
    for name,cmd,artifact in targets:
        r=measure(cmd,a.cwd,a.runs,a.warmup); r['size_mb']=Path(artifact).stat().st_size/1048576; results[name]=r
        print(f"{name:30} {r['median_ms']:8.1f}ms {r['p95_ms']:8.1f}ms {r['min_ms']:8.1f}ms | "
              f"{r['peak_ws_mb']:7.1f} MB {r['peak_commit_mb']:9.1f} MB | {r['size_mb']:7.2f} MB")
    if a.json:
        Path(a.json).write_text(json.dumps(dict(n=a.runs,warmup=a.warmup,baseline_ms=base_med,results=results),indent=2))


if __name__=='__main__':
    main()
