"""Black-box local search contracts, including optional synthetic benchmark."""
from network import BIN, WIN
from pathlib import Path
import subprocess
import tempfile
import unittest
import sys
import time
import statistics


def cli(root, command, pattern, code=0):
    p = subprocess.run([BIN, command, pattern, '--root', root], timeout=20, capture_output=True)
    if p.returncode != code:
        raise AssertionError((p.returncode, p.stderr))
    return p.stdout.decode().rstrip('\n')


class Search(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        (self.root / 'src').mkdir()

    def test_ignore_and_glob(self):
        for file in ['a.rs', 'src/b.rs', 'src/skip.rs', 'src/x.log', 'src/keep.log', '.env', 'key.pem']:
            (self.root/file).touch()
        (self.root/'.gitignore').write_text('*.log\n')
        (self.root/'src/.gitignore').write_text('skip.rs\n!keep.log\n')
        self.assertEqual(cli(self.root,'glob','**/*'),'a.rs\nsrc/b.rs\nsrc/keep.log')
        self.assertEqual(cli(self.root,'glob','*.rs'),'a.rs')
        self.assertEqual(cli(self.root,'glob','**/*.rs'),'a.rs\nsrc/b.rs')
        self.assertEqual(cli(self.root,'glob','*.py'),'No matches')
        cli(self.root,'glob','[',2)

    def test_links(self):
        with tempfile.TemporaryDirectory() as outside:
            (Path(outside)/'secret').write_text('private')
            link=self.root/'other'
            if WIN:
                subprocess.run(['cmd','/c','mklink','/J',link,outside],check=True,capture_output=True)
            else:
                link.symlink_to(outside,target_is_directory=True)
            for name in ['target','build','node_modules','.hidden']:
                (self.root/name).mkdir()
                (self.root/name/'generated').touch()
            self.assertEqual(cli(self.root,'glob','**/*'),'No matches')

    def test_encoding_lines(self):
        for i,enc in enumerate(['utf-8-sig','utf-16-le','utf-16-be']):
            text = ('\ufeff' if i else '') + 'hello\r\n中文42\r\n'
            (self.root/str(i)).write_bytes(text.encode(enc))
        (self.root/'bin').write_bytes(b'\0hello')
        (self.root/'broken').write_bytes(b'\xff\xfe\x00')
        self.assertEqual(cli(self.root,'grep',r'^中文\d+$'),'0:2:中文42\n1:2:中文42\n2:2:中文42')
        self.assertEqual(cli(self.root,'glob','**/*'),'0\n1\n2')
        for expr in ['[','a'*513]:
            cli(self.root,'grep',expr,2)

    def test_java_limits(self):
        for i in range(201):
            (self.root / str(i)).touch()
        (self.root/'0').write_bytes(('蓝'*201+'\n'+'x\n'*100).encode())
        self.assertTrue(cli(self.root,'glob','*').endswith('[truncated: 200/201]'))
        out=cli(self.root,'grep','.')
        self.assertTrue(out.endswith('[truncated: 100/101]'))
        self.assertIn('蓝'*200+'…',out)

    def test_byte_limit(self):
        for i in range(3):
            (self.root/str(i)).write_bytes((('蓝'*200+'\n')*100).encode())
        out=cli(self.root,'grep','蓝')
        self.assertIn('/300]',out)
        self.assertLess(len(out.encode()),32768)

    def test_project_budget(self):
        for i in range(257):
            (self.root/str(i)).write_bytes(b'x'*65536)
        cli(self.root,'glob','*',2)


def benchmark():
    with tempfile.TemporaryDirectory() as tmp:
        for i in range(2000):
            (Path(tmp)/f'{i}.rs').write_bytes(b'fn example() {}\n'*128)
        samples=[]
        for _ in range(5):
            start=time.perf_counter()
            result=cli(tmp,'grep','^fn example')
            samples.append(round((time.perf_counter()-start)*1000,1))
            assert result.endswith('[truncated: 100/256000]')
        print('2000 files, ms:',samples,'median',statistics.median(samples))


if __name__=='__main__':
    benchmark() if '--bench' in sys.argv else unittest.main()
