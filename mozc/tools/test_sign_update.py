"""sign_update.py のテスト。"""
import pathlib
import unittest

import sign_update


class SignUpdateTest(unittest.TestCase):
    def test_body_has_the_form_the_updater_reads(self):
        got = sign_update.body("5.13.0", "5.13.6620.100").decode()
        self.assertEqual(got.splitlines()[:3], ["asteria-update 2", "version 5.13.0", "build 5.13.6620.100"])
        self.assertIn("\nurl https://github.com/aruiki/Asteria-Japanese-IME/releases/download/v5.13.0/Asteria-Setup.exe\n", got)
        self.assertTrue(got.endswith("/releases/tag/v5.13.0\npercent 100\n"))
        self.assertTrue(sign_update.body("5.13.0", "5.13.6620.100", 10).endswith(b"\npercent 10\n"))
        for bad in (0, 101):
            with self.assertRaises(ValueError):
                sign_update.body("5.13.0", "5.13.6620.100", bad)

    def test_changes_are_short_and_few(self):
        got = sign_update.body("5.24.0", "5.24.6800.100", 10, ["速くなりました", "あ" * 40]).decode()
        self.assertTrue(got.endswith("\npercent 10\nchange 速くなりました\nchange " + "あ" * 40 + "\n"))
        for bad in (["あ" * 41], [""], ["一\n二"], [" 一"], ["一", "二", "三", "四"]):
            with self.assertRaises(ValueError):
                sign_update.body("5.24.0", "5.24.6800.100", 10, bad)

    def test_the_old_file_is_never_published(self):
        # update.txt を置くと、v5.13.0〜v5.15.0 の更新役が画面なしで入れてしまう(docs/adr/0105)。
        with self.assertRaises(SystemExit):
            sign_update.publish(pathlib.Path("update.txt"))

    def test_der_numbers_are_padded_to_32_bytes(self):
        # r は先頭の 0 で 33 バイト、s は短い。
        r, s = b"\x00" + b"\xff" * 32, b"\x01\x02"
        inner = b"\x02" + bytes([len(r)]) + r + b"\x02" + bytes([len(s)]) + s
        raw = sign_update.raw_signature(b"\x30" + bytes([len(inner)]) + inner)
        self.assertEqual(raw, b"\xff" * 32 + b"\x00" * 30 + b"\x01\x02")

    def test_signature_goes_to_der_and_back(self):
        for raw in (b"\xff" * 32 + b"\x00" * 31 + b"\x01", b"\x00" * 64, bytes(range(1, 65))):
            self.assertEqual(sign_update.raw_signature(sign_update.der_signature(raw)), raw)

    def test_public_key_blob(self):
        xy = bytes(range(64))
        self.assertEqual(sign_update.public_blob(b"ECS1\x20\x00\x00\x00" + xy), xy.hex())
        self.assertEqual(len(sign_update.public_pem(xy.hex())), 91)
        for bad in (b"ECS2\x20\x00\x00\x00" + xy, b"ECS1\x20\x00\x00\x00" + xy[:-1]):
            with self.assertRaises(ValueError):
                sign_update.public_blob(bad)

    def test_broken_der_is_refused(self):
        for bad in (b"", b"\x30\x06\x02\x01\x01\x02\x01", b"\x31\x06\x02\x01\x01\x02\x01\x01"):
            with self.assertRaises(ValueError):
                sign_update.raw_signature(bad)


if __name__ == "__main__":
    unittest.main()
