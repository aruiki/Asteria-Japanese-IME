"""prune_disk_cache.py のテスト。`python -m unittest discover -s mozc/tools -p "test_*.py"` で動く。"""
import os
import pathlib
import tempfile
import unittest

import prune_disk_cache

START = 1_766_580_000


class PruneDiskCacheTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = pathlib.Path(self.tmp.name)

    def entry(self, name: str, seconds: int, size: int = 1) -> pathlib.Path:
        """ビルドを始めてから seconds 秒後に使った結果。負の値は、前の回から使っていない結果。"""
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"x" * size)
        os.utime(path, (START + seconds, START + seconds))
        return path

    def test_only_results_used_since_the_start_stay(self):
        used = [self.entry("ac/00/00a", 0, 2), self.entry("cas/ff/ffa", 60, 3)]
        unused = [self.entry("ac/00/00b", -1, 5), self.entry("cas/1f/1fa", -86400, 7)]
        stats = prune_disk_cache.prune(self.root, START)
        self.assertEqual([p.exists() for p in used + unused], [True, True, False, False])
        self.assertEqual(stats, {"kept": 2, "kept_bytes": 5, "removed": 2, "removed_bytes": 12})

    def test_nothing_is_removed_when_this_run_used_nothing(self):
        old = self.entry("cas/00/00a", -1)
        with self.assertRaises(SystemExit):
            prune_disk_cache.prune(self.root, START)
        self.assertTrue(old.exists())


if __name__ == "__main__":
    unittest.main()
