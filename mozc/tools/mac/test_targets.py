#!/usr/bin/env python3
"""Mac で動かす単体テストの一覧を、1 行に 1 つずつ出す(docs/adr/0144)。

Windows の CI(mozc-windows.yml の「テストする」)の一覧から Windows だけのものを除き、Mac だけの試験を足す。Windows 側で試験が
増えれば、Mac でも動く。

  python3.12 mozc/tools/mac/test_targets.py <Mozc の作業ツリーの src>
"""
import pathlib
import re
import sys

WORKFLOW = pathlib.Path(__file__).resolve().parents[3] / ".github/workflows/mozc-windows.yml"
# //win32 の下にあるが、OS によらない決まりの試験。
SHARED = {"//win32/tip:asteria_refresh_test"}
MAC_ONLY = {"//base:system_util_test", "//gui/asteria_mac/settings_ui:settings_model_test"}
# この下の試験は、全部動かす。
MAC_PACKAGES = ("mac", "renderer")


def from_windows(workflow: str) -> set[str]:
    step = re.search(r"(?m)^      - name: テストする\n((?:(?!      - ).*\n)+)", workflow)
    found = set(re.findall(r"//[\w/]+:\w+", step[1])) if step else set()
    if len(found) < 20:
        raise ValueError(f"{WORKFLOW.name} の「テストする」の一覧を読めない")
    return {t for t in found if not t.startswith(("//win32", "//renderer/win32")) or t in SHARED}


def from_packages(src: pathlib.Path) -> set[str]:
    found = set()
    for package in MAC_PACKAGES:
        text = (src / package / "BUILD.bazel").read_text(encoding="utf-8")
        names = re.findall(r'(?m)^mozc_(?:objc|macos|cc)_test\(\n    name = "(\w+)"', text)
        found |= {f"//{package}:{name}" for name in names if package == "mac" or name.endswith("_macos_test")}
    return found


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    targets = from_windows(WORKFLOW.read_text(encoding="utf-8")) | MAC_ONLY | from_packages(pathlib.Path(sys.argv[1]))
    print("\n".join(sorted(targets)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
