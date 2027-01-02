#!/usr/bin/env python3
"""できた Asteria.pkg を開いて、配ってよい中身かを確かめる(docs/adr/0144)。入れはしない。

- アプリと削除用のアプリの署名が壊れていない。
- 版が version.bzl と同じ。
- AI のモデルと、新しい版を確かめる部品と、Asteria 本体の使用許諾の全文が入っている。インストーラーの画面にも全文が出る。
- プログラムが全部 Apple シリコンで動き(Qt の部品は Intel 用も含む)、対応する macOS が決めた版より新しくない。
- 作った人のフォルダーの名前が残っていない。

  python3.12 mozc/tools/mac/check_pkg.py <Asteria.pkg> --src <Mozc の作業ツリーの src> [--forbid 文字列 ...]
"""
import argparse
import html
import pathlib
import plistlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[3]
MODELS = ("genmai-310M-q8_0.gguf", "tinyswallow-1.5b-q5_k_m.gguf", "zenz-v2.5-small-q8_0.gguf")
OLDEST_MACOS = (13, 0)


def run(*args: str) -> str:
    return subprocess.run(args, check=True, capture_output=True, encoding="utf-8", errors="replace").stdout


def wanted_version(version_bzl: str) -> str:
    """version.bzl の DEFAULT_BUILD_LABEL_MACOS と同じ式。"""
    n = {k: int(v) for k, v in re.findall(r"(?m)^(MAJOR|MINOR|BUILD|REVISION) = (\d+)$", version_bzl)}
    return f"{n['MAJOR']}.{n['MINOR']}.{n['BUILD']}.{n['REVISION'] + 1}"


def words(text: str) -> str:
    return "".join(text.split())


def shows_license(page: str, license_text: str) -> bool:
    found = re.search(r'<div id="license">(.*?)</div>', page, re.S)
    return bool(found) and words(html.unescape(re.sub(r"<[^>]+>", "", found[1]))) == words(license_text)


def program_problems(name: str, load_commands: str, archs: str) -> list[str]:
    bad = [] if "arm64" in archs.split() else [f"{name}: Apple シリコンで動かない({archs.strip()})"]
    for version in re.findall(r"(?m)^\s*minos (\d+(?:\.\d+)*)", load_commands):
        if tuple(int(x) for x in version.split("."))[:2] > OLDEST_MACOS:
            bad.append(f"{name}: macOS {version} 以降でしか動かない")
    return bad


def is_program(path: pathlib.Path) -> bool:
    with path.open("rb") as f:
        return f.read(4) in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe")


def check(pkg: pathlib.Path, src: pathlib.Path, forbid: list[str]) -> list[str]:
    bad = []
    with tempfile.TemporaryDirectory() as tmp:
        top = pathlib.Path(tmp) / "pkg"
        run("/usr/sbin/pkgutil", "--expand-full", str(pkg), str(top))
        apps = {p.name: p for p in top.rglob("*.app") if p.name in ("Asteria.app", "UninstallAsteria.app")}
        if len(apps) != 2:
            return [f"アプリが足りない: {sorted(apps)}"]
        for app in apps.values():
            signed = subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", str(app)], capture_output=True, text=True)
            if signed.returncode != 0:
                bad.append(f"{app.name} の署名が壊れている: {signed.stderr.strip()}")
        contents = apps["Asteria.app"] / "Contents"
        version = plistlib.loads((contents / "Info.plist").read_bytes())["CFBundleVersion"]
        wanted = wanted_version((src / "version.bzl").read_text(encoding="utf-8"))
        if version != wanted:
            bad.append(f"版が {version}。version.bzl は {wanted}")

        files = [p for p in top.rglob("*") if p.is_file() and not p.is_symlink()]
        names = {p.name for p in files}
        bad += [f"AI のモデルがない: {m}" for m in MODELS if m not in names]
        if "asteria_updater" not in names:
            bad.append("新しい版を確かめる部品(asteria_updater)がない")
        license_text = (ROOT / "LICENSE").read_text(encoding="utf-8")
        if not (contents / "Resources/LICENSE").is_file() or (contents / "Resources/LICENSE").read_text(encoding="utf-8") != license_text:
            bad.append("アプリの中の LICENSE が、リポジトリのものと違う")
        pages = list(top.glob("Resources/*.lproj/LICENSE.html"))
        if len(pages) != 2 or not all(shows_license(p.read_text(encoding="utf-8"), license_text) for p in pages):
            bad.append("インストーラーの画面に、使用許諾の全文がない")

        for path in files:
            name = str(path.relative_to(top))
            if is_program(path):
                bad += program_problems(name, run("/usr/bin/otool", "-l", str(path)), run("/usr/bin/lipo", "-archs", str(path)))
            if path.suffix == ".gguf":
                continue
            data = path.read_bytes()
            bad += [f"{name}: 「{text}」が残っている" for text in forbid if text.encode() in data]
        print(f"版 {version}、ファイル {len(files)}、プログラム {sum(map(is_program, files))}")
    return bad


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("pkg", type=pathlib.Path)
    ap.add_argument("--src", type=pathlib.Path, required=True)
    ap.add_argument("--forbid", nargs="*", default=[], help="中に残っていてはいけない文字列(作った人のフォルダーなど)")
    args = ap.parse_args()
    bad = check(args.pkg, args.src, args.forbid)
    for line in bad:
        print(line, file=sys.stderr)
    if not bad:
        print("配ってよい中身")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
