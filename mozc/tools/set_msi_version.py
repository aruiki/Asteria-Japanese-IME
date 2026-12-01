"""Mozc の version.bzl の MAJOR・MINOR を mozc/VERSION(X.Y.Z)の X・Y にする(2026-12-01)。

MSI の ProductVersion は Mozc の MAJOR.MINOR.BUILD.REVISION(素の Mozc は 3.34.<BUILD>)。Rust 版の v5.5.x の MSI は
同じ UpgradeCode で ProductVersion 5.5.x だったので、3.34 のままの Mozc 版の MSI は「より新しい版が入っている」
(installer_oss_64bit.wxs の NEWERVERSIONDETECTED)で入らない。先頭 2 つを公開の版に合わせて、v5.5.x の上に入るようにする。
BUILD はワークフローの「版を上げる」が決める(先頭 3 つで上書きを決めるので、BUILD は毎回上げる)。

  python mozc/tools/set_msi_version.py <version.bzl> [--version-file mozc/VERSION]

書いた後、Mozc の build_tools/mozc_version.py で読み直して確かめる(読めた版を表示する)。
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def parse_base(text: str) -> tuple[int, int]:
    m = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", text.strip())
    if not m:
        raise ValueError(f"mozc/VERSION は X.Y.Z の形にする: {text.strip()!r}")
    major, minor = int(m.group(1)), int(m.group(2))
    if not (0 <= major <= 255 and 0 <= minor <= 255):
        raise ValueError(f"MSI の版の先頭 2 つは 0〜255: {major}.{minor}")
    return major, minor


def rewrite(bzl: str, major: int, minor: int) -> str:
    for name, value in (("MAJOR", major), ("MINOR", minor)):
        bzl, n = re.subn(rf"(?m)^{name} = \d+[ \t]*$", f"{name} = {value}", bzl)
        if n != 1:
            raise ValueError(f"version.bzl に {name} = <数> が 1 つだけあるはず(見つかったのは {n})")
    return bzl


def main() -> int:
    # CI のランナーはコンソールが cp1252 で、日本語の表示が UnicodeEncodeError で落ちた(2026-12-01)。
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("version_bzl", type=Path)
    ap.add_argument("--version-file", type=Path, default=ROOT / "mozc" / "VERSION")
    args = ap.parse_args()
    major, minor = parse_base(args.version_file.read_text(encoding="utf-8"))
    text = args.version_bzl.read_text(encoding="utf-8")
    args.version_bzl.write_text(rewrite(text, major, minor), encoding="utf-8", newline="")
    tool = args.version_bzl.parent / "build_tools" / "mozc_version.py"
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "version.txt"
        subprocess.run([sys.executable, str(tool), "--template_path", str(args.version_bzl),
                        "--output", str(out), "--target_platform=Windows"], check=True)
        got = dict(line.split("=", 1) for line in out.read_text(encoding="utf-8").split() if "=" in line)
    if (got.get("MAJOR"), got.get("MINOR")) != (str(major), str(minor)):
        print(f"Mozc が読んだ版 {got.get('MAJOR')}.{got.get('MINOR')} が書いた値 {major}.{minor} と違う", file=sys.stderr)
        return 1
    print(f"MSI の版: {got['MAJOR']}.{got['MINOR']}.{got.get('BUILD')}.{got.get('REVISION')}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
