"""setup_mozc_tree.ps1 が、その版の製品と同じ辞書を新しい木に置き、同じ辞書でビルドするか。

本物の Mozc とモデルは使わない。小さい git のリポジトリと、版の名前を書くだけの道具を作って確かめる(通信もしない)。
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

WORKFLOW = """env:
  MOZC_COMMIT: {commit}
    run: bazelisk build package --config release_build {define}--disk_cache=x
"""
# stage_ut_lexicon.py の代わり。どの版の道具が作ったかを書く。
GENERATOR = """import argparse, pathlib
ap = argparse.ArgumentParser()
ap.add_argument('--mozc-src')
ap.add_argument('--out', type=pathlib.Path)
(ap.parse_args().out / 'name_lexicon.tsv').write_text('{version}')
"""
# bazelisk の代わり。渡された指定を残して、できたことにする。
BAZELISK = r"""@echo off
if "%1"=="shutdown" exit /b 0
echo %* > "%~dp0args.txt"
for %%t in (converter\converter_main session\session_handler_main) do (
  mkdir bazel-bin\%%t.exe.runfiles
  echo x > bazel-bin\%%t.exe
)
"""
# -DataFrom に置いてあるもの。名前の辞書とエンジンは前の版のまま残っている。
SHARED = {'model.gguf': 'model', 'short_lexicon.tsv': 'short', 'fast_collocations.txt': 'collocations',
          'name_lexicon.tsv': 'stale', 'asteria_engine.dll': 'stale', 'asteria_system.dict': 'stale'}


def sha256(text):
    return hashlib.sha256(text.encode()).hexdigest()


def git(repo, *args):
    return subprocess.run(['git', '-C', str(repo), '-c', 'user.name=t', '-c', 'user.email=t@example.com',
                           '-c', 'core.autocrlf=false', *args], check=True, capture_output=True, text=True).stdout.strip()


def write(root, files):
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8', newline='\n')


def commit(repo, tag):
    git(repo, 'add', '-A')
    git(repo, 'commit', '-q', '-m', tag)
    git(repo, 'tag', tag)
    return git(repo, 'rev-parse', 'HEAD')


@unittest.skipUnless(os.name == 'nt', 'Windows の道具')
class SetupMozcTreeTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        self.shared = self.dir / 'shared'
        write(self.shared, SHARED)
        write(self.dir / 'bin', {'bazelisk.cmd': BAZELISK})
        for name in ('llvm', 'msys64', 'ninja', 'qt'):
            (self.dir / 'third_party' / name).mkdir(parents=True)

        mozc = self.dir / 'mozc'
        write(mozc, {'src/README.md': 'mozc\n'})
        git(self.dir, 'init', '-q', 'mozc')
        mozc_commit = commit(mozc, 'mozc')

        self.repo = self.dir / 'asteria'
        git(self.dir, 'init', '-q', 'asteria')
        (self.repo / 'mozc/tools').mkdir(parents=True)
        shutil.copy(Path(__file__).with_name('setup_mozc_tree.ps1'), self.repo / 'mozc/tools')
        patched = {'0001-kotori-branding': 'src/a.txt', '0002-kotori-lm-rerank': 'src/b.txt',
                   '0003-kotori-bundle-model': 'src/data/kotori/BUILD.bazel'}
        write(self.repo, {f'mozc/patches/{name}.patch':
                          f'diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1 @@\n+x\n'
                          for name, path in patched.items()})
        write(self.repo, {
            'training/lexicon/package.json': json.dumps({'files': [{'name': 'short_lexicon.tsv', 'sha256': sha256('short')}]}),
            'training/collocations/sources.json': json.dumps({'result_sha256': sha256('collocations')})})
        # before は名前の辞書がまだない版、old と new はある版。手元の道具は new のもの。
        for tag, define in (('before', ''), ('old', '--define=asteria_name_lexicon=true '),
                            ('new', '--define=asteria_name_lexicon=true ')):
            write(self.repo, {'.github/workflows/mozc-windows.yml': WORKFLOW.format(commit=mozc_commit, define=define)})
            if define:
                write(self.repo, {'mozc/tools/stage_ut_lexicon.py': GENERATOR.format(version=tag)})
            commit(self.repo, tag)

    def run_tool(self, version, *args):
        env = dict(os.environ, PATH=f"{self.dir / 'bin'}{os.pathsep}{os.environ['PATH']}", TMP=str(self.dir), TEMP=str(self.dir))
        # pwsh から python を通して呼ぶと、PowerShell 7 用のモジュールの場所が残って Windows PowerShell が Get-FileHash などを
        # 見つけられない。os.environ の名前は、Windows では大文字になっている。
        env.pop('PSMODULEPATH', None)
        self.result = subprocess.run(
            ['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', str(self.repo / 'mozc/tools/setup_mozc_tree.ps1'),
             '-Name', version, '-AsteriaRef', version, '-Root', str(self.dir / 'trees'), '-MozcRepo', str(self.dir / 'mozc'),
             '-ThirdParty', str(self.dir / 'third_party'), '-DataFrom', str(self.shared), '-BinRoot', str(self.dir / 'bins'), *args],
            env=env, capture_output=True, timeout=120)
        return self.dir / 'trees' / version / 'src/data/kotori'

    def output(self):
        return (self.result.stdout + self.result.stderr).decode(errors='replace')

    def assert_done(self):
        self.assertEqual(self.result.returncode, 0, self.output())

    def assert_stopped_because_of(self, reason):
        self.assertNotEqual(self.result.returncode, 0, self.output())
        # エラーの文は窓の幅で折り返されるので、空白を除いて探す。
        self.assertIn(reason, ''.join(self.output().split()))

    def assert_shared_unchanged(self):
        self.assertEqual({p.name: p.read_text() for p in self.shared.iterdir()}, SHARED)

    def test_each_version_gets_and_builds_with_its_own_name_lexicon(self):
        for version, lexicon in (('before', None), ('old', 'old'), ('new', 'new')):
            with self.subTest(version=version):
                data = self.run_tool(version, '-Snapshot', version)
                self.assert_done()
                names = data / 'name_lexicon.tsv'
                self.assertEqual(names.read_text() if names.exists() else None, lexicon)
                built_with = '--define=asteria_name_lexicon=true' in (self.dir / 'bin/args.txt').read_text()
                self.assertEqual(built_with, lexicon is not None)
                snapshot = json.loads((self.dir / 'bins' / version / 'snapshot.json').read_text(encoding='utf-8-sig'))
                self.assertEqual(snapshot['name_lexicon_sha256'], sha256(lexicon) if lexicon else '')
        self.assert_shared_unchanged()

    def test_does_not_build_when_the_define_for_the_name_lexicon_is_not_found(self):
        workflow = self.repo / '.github/workflows/mozc-windows.yml'
        write(self.repo, {'.github/workflows/mozc-windows.yml':
                          workflow.read_text(encoding='utf-8').replace('--define=asteria_name_lexicon=true ', '')})
        commit(self.repo, 'moved')
        self.run_tool('moved', '-Snapshot', 'moved')
        self.assert_stopped_because_of('--define=asteria_name_lexicon=true')
        self.assertFalse((self.dir / 'bin/args.txt').exists())

    def test_copies_only_files_that_do_not_change_between_versions(self):
        data = self.run_tool('new')
        self.assert_done()
        self.assertEqual({p.name for p in data.iterdir()},
                         {'BUILD.bazel', 'model.gguf', 'short_lexicon.tsv', 'fast_collocations.txt', 'name_lexicon.tsv'})
        # 大きいモデルだけを共有する。辞書は、この木で上書きしてもほかに及ばない。
        self.assertTrue(os.path.samefile(data / 'model.gguf', self.shared / 'model.gguf'))
        for name in ('short_lexicon.tsv', 'fast_collocations.txt', 'name_lexicon.tsv'):
            (data / name).write_text('changed in this tree')
        self.assert_shared_unchanged()

    def test_stops_when_a_shared_lexicon_is_not_the_pinned_one(self):
        for version, name in (('old', 'short_lexicon.tsv'), ('new', 'fast_collocations.txt')):
            with self.subTest(name=name):
                write(self.shared, {**SHARED, name: 'overwritten'})
                data = self.run_tool(version)
                self.assert_stopped_because_of(sha256(SHARED[name]))
                self.assertFalse((data / name).exists())

    def test_stops_on_a_tree_whose_name_lexicon_was_linked_by_the_former_tool(self):
        data = self.run_tool('old')
        names = data / 'name_lexicon.tsv'
        names.unlink()
        os.link(self.shared / 'name_lexicon.tsv', names)
        self.run_tool('old')
        self.assert_stopped_because_of('name_lexicon.tsv')
        # 消してから動かし直すと、その版の辞書になる。共有していた元は変わらない。
        names.unlink()
        self.run_tool('old')
        self.assert_done()
        self.assertEqual(names.read_text(), 'old')
        self.assert_shared_unchanged()


if __name__ == '__main__':
    unittest.main()
