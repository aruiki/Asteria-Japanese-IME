"""Mac 版の pkg を作って公開する道具のテスト(docs/adr/0144)。どの OS でも動く。

  python3 -m unittest discover -s mozc/tools/mac -p test_mac_release.py
"""
import html
import pathlib
import re
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]
import check_pkg  # noqa: E402
import release_tag  # noqa: E402
import test_targets  # noqa: E402
import tested_build  # noqa: E402

WORKFLOW = (check_pkg.ROOT / tested_build.MAC_WORKFLOW).read_text(encoding="utf-8")


class MacReleaseTest(unittest.TestCase):
    def test_tags_start_with_mac_and_are_never_latest(self):
        tags = ["v5.23.0", "v5.23.0-beta.4", "mac-v5.22.0-beta.7"]
        want = {"TAG": "mac-v5.23.0-beta.1", "PRERELEASE": "true", "MAKE_LATEST": "false"}
        self.assertEqual(release_tag.next_mac_beta("5.23.0", tags), want)
        self.assertEqual(release_tag.next_mac_beta("5.23.0", tags + ["mac-v5.23.0-beta.1"])["TAG"], "mac-v5.23.0-beta.2")
        with self.assertRaises(ValueError):
            release_tag.next_mac_beta("5.23", tags)

    def test_mac_tags_do_not_change_windows_releases(self):
        got = release_tag.next_release("5.24.0", "beta", ["mac-v5.24.0-beta.3", "mac-v5.24.0"])
        self.assertEqual(got["TAG"], "v5.24.0-beta.1")

    def test_the_workflow_only_makes_prereleases(self):
        commands = re.findall(r"gh release create(?:.*\\\n)*.*", WORKFLOW)
        self.assertEqual(len(commands), 1)
        self.assertIn(" --prerelease --latest=false ", commands[0])

    def test_only_a_finished_mac_build_of_main_is_published(self):
        run = {"path": tested_build.MAC_WORKFLOW, "head_repository": {"full_name": tested_build.REPO}, "head_branch": "main",
               "event": "workflow_dispatch", "status": "completed", "conclusion": "success"}
        files = [{"name": "Asteria.pkg", "expired": False}]
        check = lambda r, f: tested_build.check_run(r, f, tested_build.REPO, tested_build.MAC_WORKFLOW, tested_build.MAC_FILES)  # noqa: E731
        self.assertEqual(check(run, files), [])
        for change in ({"path": tested_build.WORKFLOW}, {"head_branch": "x"}, {"conclusion": "failure"}):
            self.assertEqual(len(check(run | change, files)), 1, change)
        self.assertEqual(len(check(run, [])), 1)

    def test_windows_only_tests_are_left_out(self):
        targets = test_targets.from_windows(test_targets.WORKFLOW.read_text(encoding="utf-8"))
        self.assertIn("//session:session_test", targets)
        self.assertEqual({t for t in targets if t.startswith("//win32")}, test_targets.SHARED)
        with self.assertRaises(ValueError):
            test_targets.from_windows("      - name: テストする\n        run: bazelisk test //a:b\n")

    def test_version_follows_version_bzl(self):
        text = "MAJOR = 5\nMINOR = 23\nBUILD_OSS = 6331\nBUILD = 6470\nREVISION = 100\n"
        self.assertEqual(check_pkg.wanted_version(text), "5.23.6470.101")

    def test_the_whole_license_must_be_shown(self):
        text = "GNU <AGPL>\n\n  Version 3\n"
        page = f'<body><div id="license"><p>{html.escape("GNU <AGPL>")}</p>\n<p>Version 3</p></div></body>'
        self.assertTrue(check_pkg.shows_license(page, text))
        self.assertFalse(check_pkg.shows_license(page.replace("Version 3", ""), text))
        self.assertFalse(check_pkg.shows_license("<body></body>", text))

    def test_programs_must_run_on_the_oldest_supported_mac(self):
        self.assertEqual(check_pkg.program_problems("a", "    minos 13.0\n", "arm64\n"), [])
        self.assertEqual(len(check_pkg.program_problems("a", "    minos 27.0\n", "arm64\n")), 1)
        self.assertEqual(check_pkg.program_problems("a", "    minos 11.0\n    minos 13.0\n", "x86_64 arm64\n"), [])
        self.assertEqual(len(check_pkg.program_problems("a", "    minos 13.0\n", "x86_64\n")), 1)


if __name__ == "__main__":
    unittest.main()
