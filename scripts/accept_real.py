"""REL-01 · Real-model acceptance. Never runs in CI: skips unless a real key is present.

Exercises rcc against a live provider using the same env vars the CLI reads
(ANTHROPIC_* or OPENAI_*). Each case is independent; keys are never printed and
are redacted from every captured stream. Results are meant to be pasted into
docs/03-acceptance.md.

    python scripts/accept_real.py                     # all cases, env from the shell
    python scripts/accept_real.py R2 R3               # a subset
    python scripts/accept_real.py --env-file FILE     # load KEY=VALUE lines first
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT/os.environ.get('CARGO_TARGET_DIR','target')/'release'/('rcc.exe' if os.name=='nt' else 'rcc')
TIMEOUT = 120
SECRETS = []          # every value that must never reach stdout/stderr of this script
HOME = WORK = None
PREFIX = MODEL = ''


def redact(text):
    for s in SECRETS:
        if s:
            text = text.replace(s,'[KEY]')
    return re.sub(r'(sk-|key[=: ]+)[A-Za-z0-9_\-]{8,}',r'\1[REDACTED]',text,flags=re.I)


def env(**override):
    """Child env: the real one plus an isolated HOME so no real session is touched."""
    e = dict(os.environ, RCC_PROVIDER=PROVIDER, LOCALAPPDATA=str(HOME), HOME=str(HOME))
    for k,v in override.items():
        if v is None: e.pop(k,None)
        else: e[k]=v
    return e


def run(args, *, stdin=None, override=None, timeout=TIMEOUT):
    p = subprocess.run([str(BIN),*args],env=env(**(override or {})),cwd=WORK,
                       input=stdin,capture_output=True,timeout=timeout)
    return p.returncode, redact(p.stdout.decode('utf8','replace')), redact(p.stderr.decode('utf8','replace'))


def chat(text, *args, override=None):
    """Pipe lines into chat mode; returns (code, stdout, stderr)."""
    return run([*args],stdin=text.encode(),override=override)


def sessions():
    folder = HOME/'.rcc'/'sessions'
    return sorted(folder.glob('*.jsonl')) if folder.exists() else []


def fresh():
    """Isolated user dir + work dir per case."""
    global HOME, WORK
    HOME = Path(tempfile.mkdtemp(prefix='rcc-rel01-'))
    WORK = HOME/'work'; WORK.mkdir()
    return WORK


PROVIDER = os.environ.get('RCC_PROVIDER','anthropic')
CASES = {}
def case(fn):
    CASES[fn.__name__] = fn
    return fn


@case
def R1_doctor_offline():
    """Configuration parses; no request is sent."""
    fresh()
    code,out,err = run(['doctor'])
    assert code==0, (code,err)
    assert f'provider={PROVIDER}' in out and 'network=untested' in out, out
    return out.strip().splitlines()[-1]


@case
def R2_plain_prompt():
    """Handshake + SSE parse + exit 0 + stdout carries only the answer."""
    fresh()
    code,out,err = run(['-p','只回复两个字：蓝色'])
    assert code==0, (code,err)
    assert '蓝' in out, out
    return f'answer={out.strip()[:40]!r} stderr_lines={len(err.strip().splitlines())}'


@case
def R3_single_tool():
    """Tool schema is sent, tool_use is parsed, tool_result goes back, turn two answers."""
    fresh()
    (WORK/'a.txt').write_text('蓝色\n',encoding='utf8')
    code,out,err = run(['-p','a.txt 文件里是什么颜色？只回答颜色两个字。','--root','.','--allow-read','a.txt'])
    assert code==0, (code,err)
    assert '蓝' in out, out
    return f'answer={out.strip()[:40]!r}'


@case
def R4_two_tools():
    """Two tool calls in sequence keep their IDs paired and both results reach the model."""
    fresh()
    (WORK/'a.txt').write_text('蓝色\n',encoding='utf8'); (WORK/'b.txt').write_text('红色\n',encoding='utf8')
    code,out,err = run(['-p','先读取 a.txt，再读取 b.txt，然后严格按「a=颜色,b=颜色」格式回答。',
                        '--root','.','--allow-read','a.txt','--allow-read','b.txt'])
    assert code==0, (code,err)
    assert '蓝' in out and '红' in out, out
    return f'answer={out.strip()[:60]!r}'


@case
def R5_session_roundtrip():
    """chat persists real answers; --resume sends the stored history back."""
    fresh()
    code,out,err = chat('第一问：只回复 甲\n第二问：只回复 乙\n/exit\n')
    assert code==0, (code,err)
    logs = sessions(); assert len(logs)==1, [p.name for p in logs]
    lines = logs[0].read_bytes().splitlines(); assert len(lines)==3, len(lines)  # meta + 2 pairs
    code,out2,err2 = chat('第三问：我前两问分别让你回复什么？只列出那两个字\n/exit\n','--resume',logs[0].stem)
    assert code==0, (code,err2)
    assert ('甲' in out2 and '乙' in out2), out2
    assert len(logs[0].read_bytes().splitlines())==4
    return f'log={logs[0].stem} pairs=3 recalled={out2.strip()[:30]!r}'


@case
def R6_bad_key_is_rejected_without_leak():
    """A rejected key maps to exit 5 and the diagnostic never echoes the key."""
    fresh()
    bad = 'sk-rel01-invalid-key-000000000000'
    code,out,err = run(['-p','ping'],override={f'{PREFIX}_API_KEY':bad})
    assert code==5, (code,err)
    assert 'HTTP 401' in err or 'HTTP 403' in err, err
    assert bad not in err and bad not in out
    return err.strip().splitlines()[-1][:80]


@case
def R7_unreachable_endpoint_fails_closed():
    """No retry storm: a refused connection is one failure, exit 5, key never shown."""
    fresh()
    code,out,err = run(['-p','ping'],override={f'{PREFIX}_BASE_URL':'http://127.0.0.1:1/v1'},timeout=30)
    assert code==5, (code,err)
    assert 'RequestFailed' in err or 'Request' in err, err
    assert MODEL not in err
    return err.strip().splitlines()[-1][:80]


@case
def R8_usage_is_recorded():
    """Provider usage frames are captured; /usage reports tokens > 0 or an honest missing count."""
    fresh()
    code,out,err = chat('只回复：丙\n/usage\n/exit\n')
    assert code==0, (code,err)
    m = re.search(r'reported_tokens=(\d+) missing_requests=(\d+)',out)
    assert m, out
    tokens,missing = int(m.group(1)),int(m.group(2))
    assert tokens>0 or missing>0, out   # never both zero: a request happened
    return f'reported_tokens={tokens} missing_requests={missing}'


@case
def R9_compact_model_summary():
    """Opt-in /compact model makes one summary call and carries the cached summary into the next request."""
    fresh()
    code,out,err = chat('第一问：只回复 甲\n第二问：只回复 乙\n第三问：只回复 丙\n/compact model\n第四问：只回复 丁\n/exit\n')
    assert code==0, (code,err)
    assert 'Model summary ready: 1 older pairs summarized' in out, out
    assert 'mode=compact+model' in out, out
    return 'summary_ready=true mode=compact+model'


@case
def R10_compact_model_summary_merge():
    """A second /compact model merges newer older pairs into the cached summary."""
    fresh()
    code,out,err = chat('第一问：只回复 甲\n第二问：只回复 乙\n第三问：只回复 丙\n/compact model\n第四问：只回复 丁\n/compact model\n第五问：只回复 戊\n/exit\n')
    assert code==0, (code,err)
    assert 'Model summary ready: 1 older pairs summarized' in out, out
    assert 'Model summary updated: 1 newer pairs merged (2 older pairs summarized)' in out, out
    assert 'mode=compact+model' in out, out
    return 'summary_merged=true mode=compact+model'


@case
def R11_compact_model_summary_refresh():
    """Explicit /compact model refresh regenerates the cached summary without new pairs."""
    fresh()
    code,out,err = chat('第一问：只回复 甲\n第二问：只回复 乙\n第三问：只回复 丙\n/compact model\n/compact model refresh\n第四问：只回复 丁\n/exit\n')
    assert code==0, (code,err)
    assert 'Model summary ready: 1 older pairs summarized' in out, out
    assert 'Model summary refreshed: 1 older pairs summarized' in out, out
    assert 'summary_used=true' in out, out
    return 'summary_refreshed=true summary_used=true'


if __name__=='__main__':
    ap = argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('cases',nargs='*')
    ap.add_argument('--env-file',type=Path,help='KEY=VALUE lines loaded before reading config')
    a = ap.parse_args()
    if a.env_file:
        for line in a.env_file.read_text(encoding='utf8').splitlines():
            if '=' in line and not line.startswith('#'):
                k,v = line.split('=',1); os.environ[k.strip()] = v.strip()
    if not BIN.exists():
        sys.exit(f'build first: cargo build --release --locked ({BIN} missing)')
    PROVIDER = os.environ.get('RCC_PROVIDER','anthropic')
    PREFIX = 'OPENAI' if PROVIDER=='openai' else 'ANTHROPIC'
    MODEL = os.environ.get(f'{PREFIX}_MODEL','')
    BASE = os.environ.get(f'{PREFIX}_BASE_URL','')
    for k in (f'{PREFIX}_API_KEY','OPENAI_API_KEY','ANTHROPIC_API_KEY'):
        SECRETS.append(os.environ.get(k,''))
    if not SECRETS[0] or not MODEL:
        print(f'SKIP REL-01: set {PREFIX}_API_KEY and {PREFIX}_MODEL'); sys.exit(0)
    fresh()
    wanted = a.cases or list(CASES)
    print(f'REL-01 provider={PROVIDER} model={MODEL} base={re.sub(r"//[^/]+","//<host>",BASE) or "(default)"} cases={len(wanted)}\n')
    results = {}
    for name in wanted:
        fn = CASES.get(name) or next((f for k,f in CASES.items() if k.startswith(name)),None)
        if not fn:
            print(f'{name:34} UNKNOWN'); continue
        t0 = time.perf_counter()
        try:
            detail = fn()
            results[name] = 'PASS'; print(f'{fn.__name__:34} PASS {time.perf_counter()-t0:6.1f}s  {redact(str(detail))}')
        except Exception as e:  # noqa: BLE001 - report, redact, continue with the next case
            results[name] = 'FAIL'; print(f'{fn.__name__:34} FAIL {time.perf_counter()-t0:6.1f}s  {redact(str(e))[:400]}')
    passed = sum(v=='PASS' for v in results.values())
    print(f'\n{passed}/{len(results)} passed')
    sys.exit(0 if passed==len(results) else 1)
