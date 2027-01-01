"""tested_build.py のテスト。`python -m unittest discover -s mozc/tools -p test_tested_build.py` で動く。"""
import pathlib
import subprocess
import tempfile
import unittest

import tested_build as tb

WORKFLOW = """on:
  workflow_dispatch:
    inputs:
      channel:
        type: choice
  push:
    branches: [main]
    paths:
      - .github/workflows/mozc-windows.yml
      - mozc/**
      - '!mozc/README.md'
      # 注記は読まない。
      - '!mozc/tools/**'
      - Cargo.lock

permissions:
  contents: write
"""


def run(**change) -> dict:
    return {"path": tb.WORKFLOW, "head_repository": {"full_name": tb.REPO}, "head_branch": "main", "event": "push",
            "status": "completed", "conclusion": "success"} | change


def artifacts(**expired) -> list[dict]:
    return [{"name": n, "expired": expired.get(n.split(".")[0], False)} for n in tb.MSIS]


class CheckRunTest(unittest.TestCase):
    def test_finished_build_of_main(self):
        for event in ("push", "workflow_dispatch"):
            self.assertEqual(tb.check_run(run(event=event), artifacts(), tb.REPO), [])
        self.assertEqual(tb.check_run(run(path=tb.WORKFLOW + "@main"), artifacts(), tb.REPO), [])

    def test_other_builds(self):
        for change in ({"path": ".github/workflows/ci.yml"}, {"head_branch": "fix/x"}, {"event": "pull_request"},
                       {"head_repository": {"full_name": "someone/Asteria-Japanese-IME"}}, {"head_repository": None},
                       {"conclusion": "failure"}, {"conclusion": "cancelled"},
                       {"status": "in_progress", "conclusion": None}):
            self.assertEqual(len(tb.check_run(run(**change), artifacts(), tb.REPO)), 1, change)

    def test_msi_is_gone(self):
        self.assertEqual(tb.check_run(run(), artifacts(AsteriaCuda64=True), tb.REPO),
                         ["AsteriaCuda64.msi が残っていない"])
        self.assertEqual(len(tb.check_run(run(), [], tb.REPO)), 4)


class BuildPathsTest(unittest.TestCase):
    def test_reads_only_the_push_paths(self):
        self.assertEqual(tb.build_paths(WORKFLOW), [
            ":(top,glob).github/workflows/mozc-windows.yml", ":(top,glob)mozc/**", ":(top,glob,exclude)mozc/README.md",
            ":(top,glob,exclude)mozc/tools/**", ":(top,glob)Cargo.lock"])

    def test_missing_paths_stop_the_release(self):
        with self.assertRaises(ValueError):
            tb.build_paths("on:\n  push:\n    branches: [main]\n")

    def test_the_real_workflow(self):
        paths = tb.build_paths((tb.ROOT / tb.WORKFLOW).read_text(encoding="utf-8"))
        self.assertIn(":(top,glob)mozc/**", paths)
        self.assertIn(":(top,glob)crates/**", paths)
        self.assertIn(":(top,glob,exclude)mozc/release-notes.md", paths)
        # 版は MSI の中に書かれるので、変えたら組み立て直す。
        self.assertNotIn(":(top,glob,exclude)mozc/VERSION", paths)


class CheckSourceTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = pathlib.Path(tmp.name)
        self.git("init", "-q", "-b", "main")
        self.built = self.commit({tb.WORKFLOW: WORKFLOW, "mozc/VERSION": "5.23.0\n", "mozc/patches/0001.patch": "a\n",
                                  "mozc/README.md": "a\n", "docs/a.md": "a\n"})

    def git(self, *args: str) -> str:
        return subprocess.run(["git", "-C", str(self.root), "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false",
                               "-c", "user.name=t", "-c", "user.email=t@example.com", *args],
                              check=True, capture_output=True, encoding="utf-8").stdout.strip()

    def commit(self, files: dict[str, str]) -> str:
        for name, text in files.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="\n")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")
        return self.git("rev-parse", "HEAD")

    def test_same_commit(self):
        self.assertEqual(tb.check_source(self.built, self.root), [])

    def test_notes_and_tools_may_change(self):
        self.commit({"mozc/README.md": "b\n", "docs/a.md": "b\n", "mozc/tools/x.py": "b\n"})
        self.assertEqual(tb.check_source(self.built, self.root), [])

    def test_changed_contents(self):
        self.commit({"mozc/VERSION": "5.23.1\n", "mozc/patches/0002.patch": "b\n"})
        self.assertEqual(tb.check_source(self.built, self.root),
                         ["組み立てた後に変わっている: mozc/VERSION", "組み立てた後に変わっている: mozc/patches/0002.patch"])

    def test_commit_outside_the_history(self):
        self.git("switch", "-q", "-c", "other")
        other = self.commit({"docs/a.md": "c\n"})
        self.git("switch", "-q", "main")
        for sha in (other, "0" * 40):
            self.assertEqual(len(tb.check_source(sha, self.root)), 1)


if __name__ == "__main__":
    unittest.main()
