"""sign_notice.py のテスト。本物の鍵も公開先も使わない。

  python3 -m unittest discover -s mozc/tools/mac -p test_sign_notice.py
"""
import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import sign_notice as sn  # noqa: E402

TAG, BUILD, SHA = "mac-v5.23.0-beta.2", "5.23.6470.101", "ab" * 32
PASS = "試しの 合い言葉 \"$x\" 0123456789"


def rust(*keys: str) -> str:
    rows = "".join("[" + ", ".join(f"0x{k[i:i + 2]}" for i in range(0, 128, 2)) + "]," for k in keys)
    return f"pub const PUBLIC_KEYS: &[[u8; 64]] = &[[0x01]];\npub const MAC_PUBLIC_KEYS: &[[u8; 64]] = &[{rows}];\n"


class SignNoticeTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.key, self.other = (pathlib.Path(self.tmp.name) / n for n in ("key.pem", "other.pem"))
        for path in (self.key, self.other):
            sn.new_key(path, PASS)

    def test_notice_points_to_the_mac_release(self):
        lines = sn.body(TAG, BUILD, SHA, 10, ["速くなりました"]).decode("utf-8").splitlines()
        base = "https://github.com/aruiki/Asteria-Japanese-IME/releases"
        self.assertEqual(lines, ["asteria-mac-update 2", "version 5.23.0-beta.2", f"build {BUILD}", f"url {base}/download/{TAG}/Asteria.pkg",
                                 f"notes {base}/tag/{TAG}", f"sha256 {SHA}", "percent 10", "change 速くなりました"])
        for bad in (("v5.23.0", BUILD, SHA, 10, []), (TAG, "5.23", SHA, 10, []), (TAG, BUILD, "ab", 10, []),
                    (TAG, BUILD, SHA, 0, []), (TAG, BUILD, SHA, 10, ["あ" * 41])):
            with self.assertRaises(ValueError):
                sn.body(*bad)

    def test_only_the_tested_pkg_is_signed(self):
        def release(digest: str, draft: bool = False) -> dict:
            return {"draft": draft, "assets": [{"name": "checksums.txt", "digest": "x"}, {"name": "Asteria.pkg", "digest": digest}]}

        sn.check_published(release(f"sha256:{SHA}"), SHA)
        for bad in (release("sha256:" + "cd" * 32), release(f"sha256:{SHA}", draft=True), {"draft": False, "assets": []}):
            with self.assertRaises(SystemExit):
                sn.check_published(bad, SHA)

    def test_the_key_is_useless_without_its_passphrase(self):
        self.assertTrue(self.key.read_bytes().startswith(b"-----BEGIN ENCRYPTED PRIVATE KEY-----"))
        self.assertEqual(self.key.stat().st_mode & 0o777, 0o600)
        with self.assertRaises(SystemExit):
            sn.public_key(self.key, PASS + "x")
        with self.assertRaises(SystemExit):
            sn.new_key(self.key.with_name("short.pem"), "short")
        before = self.key.read_bytes()
        with self.assertRaises(FileExistsError):
            sn.new_key(self.key, PASS)
        self.assertEqual(self.key.read_bytes(), before)

    def test_only_notices_signed_by_a_key_in_the_app_are_published(self):
        data = sn.body(TAG, BUILD, SHA, 100, [])
        keys = sn.app_keys(rust(sn.public_key(self.other, PASS), sn.public_key(self.key, PASS)))
        self.assertEqual(keys, [sn.public_key(self.other, PASS), sn.public_key(self.key, PASS)])
        good = sn.signed(data, self.key, PASS)
        sn.check_notice(good, keys)
        for bad in (good.replace(b"5.23.0", b"5.99.0"), data, good + b"x\n", good.replace(b"asteria-mac-update", b"asteria-update")):
            with self.assertRaises(SystemExit):
                sn.check_notice(bad, keys)
        for wrong in ([], [sn.public_key(self.other, PASS)]):
            with self.assertRaises(SystemExit):
                sn.check_notice(good, wrong)
        self.assertEqual(sn.app_keys(rust()), [])


if __name__ == "__main__":
    unittest.main()
