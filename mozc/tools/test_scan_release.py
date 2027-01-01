"""公開前の検査が、はっきり「脅威なし」と出たときだけ通ること。"""
import contextlib
import datetime
import io
import json
import os
import pathlib
import tempfile
import unittest
from unittest import mock

import scan_release
from check_release import Checks

CLEAN = "Scan starting... Scan finished. Scanning C:\\x\\a.exe found no threats."
FOUND = "Scanning C:\\x\\a.exe found 1 threats. Threat : Trojan:Win32/Wacatac.H!ml"


def quiet(f, *args, **kw):
    with contextlib.redirect_stdout(io.StringIO()) as out:
        result = f(*args, **kw)
    return result, out.getvalue()


class VerdictTest(unittest.TestCase):
    def test_only_an_explicit_clean_answer_passes(self):
        self.assertTrue(scan_release.is_clean(0, CLEAN))
        self.assertFalse(scan_release.is_clean(2, FOUND))
        self.assertFalse(scan_release.is_clean(2, "CmdTool: Failed with hr = 0x80508023."))
        self.assertFalse(scan_release.is_clean(0, ""))
        self.assertFalse(scan_release.is_clean(0, "Scanning C:\\x\\a.exe was skipped."))


class ScannerStateTest(unittest.TestCase):
    NOW = datetime.datetime(2027, 1, 2, 0, 0, 0)

    def ready(self, updated="2027-01-01T12:00:00", on=True, answer=(1, "C:\\w is not excluded. Exit code is 1.")):
        check = Checks()
        status = json.dumps({"on": on, "engine": "1.1", "version": "1.469", "updated": updated})
        with mock.patch.object(scan_release, "ps", return_value=status), \
                mock.patch.object(scan_release, "call", return_value=answer):
            quiet(scan_release.check_scanner, "mp", pathlib.Path("C:/w"), check, self.NOW)
        return check.ok

    def test_ready(self):
        self.assertTrue(self.ready())

    def test_old_definitions_or_stopped_defender_do_not_pass(self):
        self.assertFalse(self.ready(updated="2026-12-30T00:00:00"))
        self.assertFalse(self.ready(on=False))

    def test_excluded_or_unknown_folder_does_not_pass(self):
        # 除外された場所では、調べていなくても「脅威なし」と出る。管理者でなくて分からないときも通さない。
        self.assertFalse(self.ready(answer=(0, "C:\\w is excluded")))
        self.assertFalse(self.ready(answer=(2, "[Failed][0x80070005] アクセスが拒否されました。")))


class PrepareRunnerTest(unittest.TestCase):
    def prepare(self, answer):
        check = Checks()
        with tempfile.TemporaryDirectory() as d, \
                mock.patch.dict(os.environ, {"RUNNER_ENVIRONMENT": "github-hosted"}), \
                mock.patch.object(scan_release, "EICAR", ("x",)), \
                mock.patch.object(scan_release.subprocess, "run"), \
                mock.patch.object(scan_release, "scan_file", return_value=answer):
            quiet(scan_release.prepare_runner, "mp", pathlib.Path(d), check)
        return check.ok

    def test_the_sample_must_be_found(self):
        self.assertTrue(self.prepare((2, "Threat : Virus:DOS/EICAR_Test_File file:C:\\w\\eicar.com")))
        self.assertFalse(self.prepare((0, "Scanning C:\\w\\eicar.com found no threats.")))
        self.assertFalse(self.prepare((2, "Scanning C:\\w\\eicar.com failed")))

    def test_refuses_to_change_an_ordinary_pc(self):
        with mock.patch.dict(os.environ), mock.patch.object(scan_release.subprocess, "run") as run:
            os.environ.pop("RUNNER_ENVIRONMENT", None)
            with self.assertRaises(SystemExit):
                scan_release.prepare_runner("mp", pathlib.Path("."), Checks())
        run.assert_not_called()


class ScanTest(unittest.TestCase):
    def test_a_detection_inside_the_msi_is_reported_by_name(self):
        with tempfile.TemporaryDirectory() as d:
            root = pathlib.Path(d)
            msi, good, bad = root / "Asteria64.msi", root / "mozc_server.exe", root / "mozc_tool.exe"
            for p in (msi, good, bad):
                p.write_bytes(p.name.encode())
            check = Checks()
            with mock.patch.object(scan_release, "extract", return_value=[good, bad]), \
                    mock.patch.object(scan_release, "scan_file",
                                      side_effect=lambda mp, path: (2, FOUND) if path == bad else (0, CLEAN)):
                _, out = quiet(scan_release.scan, "mp", [msi], root, check)
        self.assertFalse(check.ok)
        ng = [line for line in out.splitlines() if line.startswith("NG")]
        self.assertEqual(len(ng), 1)
        self.assertIn("mozc_tool.exe", ng[0])
        self.assertIn("Wacatac", ng[0])

    def test_a_file_blocked_by_protection_is_reported_by_name(self):
        check = Checks()
        with mock.patch.object(scan_release, "scan_file", return_value=(2, FOUND)):
            _, out = quiet(scan_release.scan, "mp", [pathlib.Path("no-such-folder/bad.exe")], pathlib.Path("."), check)
        self.assertFalse(check.ok)
        self.assertIn("NG  bad.exe", out)


if __name__ == "__main__":
    unittest.main()
