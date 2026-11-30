"""set_msi_version.py のテスト。"""

import unittest
from pathlib import Path

import set_msi_version as smv

BZL = "MAJOR = 3\n\nMINOR = 34\n\nBUILD_OSS = 6331\n\nBUILD = 6464\nREVISION = 100\n"


class SetMsiVersionTest(unittest.TestCase):
    def test_rewrites_major_and_minor_only(self):
        out = smv.rewrite(BZL, 5, 6)
        self.assertIn("MAJOR = 5\n", out)
        self.assertIn("MINOR = 6\n", out)
        self.assertIn("BUILD = 6464\n", out)
        self.assertIn("BUILD_OSS = 6331\n", out)
        # 後ろの空行を消さない(\s が改行に合って空行を飲み込んでいた)。
        self.assertEqual(out.count("\n"), BZL.count("\n"))

    def test_rejects_bad_version(self):
        for bad in ("5.6", "v5.6.0", "5.256.0"):
            with self.assertRaises(ValueError):
                smv.parse_base(bad)

    def test_repo_version_is_above_rust_releases(self):
        # Rust 版 v5.5.x の MSI(同じ UpgradeCode、ProductVersion 5.5.x)の上に入ること。
        base = smv.parse_base((Path(__file__).resolve().parents[1] / "VERSION").read_text())
        self.assertGreater(base, (5, 5))


if __name__ == "__main__":
    unittest.main()
