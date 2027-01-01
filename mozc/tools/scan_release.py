"""公開する前に、配布物の中身を Microsoft Defender で 1 つずつ調べる(#521、docs/adr/0129)。

公開の実行(Actions の「Mozc (Windows)」)は、外から見えない下書きのリリースを作って止まる。この道具が下書きから
配布物を受け取り、Setup.exe・MSI と、MSI を展開した中の exe・dll を 1 つずつ調べる。全部通ったときだけ、--publish で公開に切り替える。

使い方(管理者の PowerShell で動かす。管理者でないと、調べる場所が Defender の除外に入っていないかを確かめられない):
  python mozc/tools/scan_release.py v5.23.0 --work <空きのあるフォルダー>            調べるだけ
  python mozc/tools/scan_release.py v5.23.0 --work <フォルダー> --publish            全部通ったら公開に切り替える
  python mozc/tools/scan_release.py --local <MSI か exe> [...] --work <フォルダー>   手元の候補を調べる

- 見つけても、消したり隔離したりはさせない(-DisableRemediation)。ファイルをどこかへ送ることもしない。
- 1 つでも検出されたら終了コード 1 で、公開しない。検出を避けるために中身を隠したり、紛らわせたりしない。
- 通っても、利用者の PC で検出されないとは限らない。「!ml」の付く検出は、PC の設定や日によって結果が変わる。
"""
import argparse
import datetime
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

from check_release import DOWNLOADS_REPO, REPO, SETUP_EXE, Checks, ps, run

MAX_DEFINITION_AGE = datetime.timedelta(days=1)


def find_scanner() -> pathlib.Path:
    """新しい版の MpCmdRun.exe。更新で入る版が ProgramData にあれば、それを使う。"""
    base = pathlib.Path(os.environ["ProgramData"]) / "Microsoft/Windows Defender/Platform"
    found = [p for p in base.glob("*/MpCmdRun.exe") if re.match(r"\d", p.parent.name)]
    if found:
        return max(found, key=lambda p: [int(x) for x in re.findall(r"\d+", p.parent.name)])
    return pathlib.Path(os.environ["ProgramFiles"]) / "Windows Defender/MpCmdRun.exe"


def call(cmd) -> tuple[int, str]:
    """終了コードと出力。MpCmdRun は検出も失敗も 2 を返すので、呼び出し側が文面も見る。"""
    r = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, encoding="utf-8", errors="replace")
    return r.returncode, " ".join((r.stdout + r.stderr).split())


def not_excluded(code: int, out: str) -> bool:
    """-CheckExclusion の答えが「除外されていない」か。確かめられないとき(管理者でないなど)も False。"""
    return "is not excluded" in out.lower()


def is_clean(code: int, out: str) -> bool:
    """「脅威なし」とはっきり出たときだけ通す。飛ばした・失敗した・読めない出力は通さない。"""
    low = out.lower()
    return code == 0 and "found no threats" in low and "skipped" not in low


def check_scanner(scanner, work: pathlib.Path, check, now=None) -> None:
    """Defender が動いていて、定義が新しく、調べる場所が除外に入っていないか。"""
    status = json.loads(ps("$s = Get-MpComputerStatus; @{ on = $s.AntivirusEnabled; engine = $s.AMEngineVersion;"
                           " version = $s.AntivirusSignatureVersion;"
                           " updated = $s.AntivirusSignatureLastUpdated.ToUniversalTime().ToString('s') } | ConvertTo-Json"))
    now = now or datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None)
    age = now - datetime.datetime.fromisoformat(status["updated"])
    check(bool(status["on"]), "Microsoft Defender が動いている")
    check(age <= MAX_DEFINITION_AGE,
          f"定義 {status['version']}(エンジン {status['engine']}、{age.total_seconds() / 3600:.0f} 時間前)が 1 日以内のもの")
    code, out = call([scanner, "-CheckExclusion", "-Path", work])
    check(not_excluded(code, out), f"調べる場所が Defender の除外に入っていない: {work}"
          + ("" if not_excluded(code, out) else f"(答え: {out[:160]}。管理者の PowerShell で動かす)"))


def extract(msi: pathlib.Path, dest: pathlib.Path) -> list[pathlib.Path]:
    """MSI を入れずに展開し、中の exe・dll を返す。"""
    shutil.rmtree(dest, ignore_errors=True)
    subprocess.run(["msiexec", "/a", str(msi), "/qn", f"TARGETDIR={dest}"], check=True)
    return sorted((p for p in dest.rglob("*") if p.suffix.lower() in (".exe", ".dll")), key=lambda p: p.name.lower())


def scan(scanner, files, work: pathlib.Path, check) -> None:
    """配布物と、MSI の中の exe・dll を 1 つずつ調べる。"""
    for top in files:
        inner = extract(top, work / "ext" / top.stem) if top.suffix.lower() == ".msi" else []
        for path in [top, *inner]:
            with path.open("rb") as f:
                sha = hashlib.file_digest(f, "sha256").hexdigest()
            code, out = call([scanner, "-Scan", "-ScanType", "3", "-File", path, "-DisableRemediation"])
            clean = is_clean(code, out)
            check(clean, f"{top.name if path == top else top.name + ' の ' + path.name}  {sha}"
                  + ("" if clean else f"  終了コード {code}: {out[-300:]}"))


def release(repo: str, tag: str) -> dict:
    """下書きも含めて、タグの名前でリリースを読む。"""
    return json.loads(run(["gh", "release", "view", tag, "--repo", repo, "--json", "isDraft,isPrerelease,assets"]))


def fetch(tag: str, dest: pathlib.Path, check) -> tuple[list[pathlib.Path], dict]:
    """両方のリポジトリから配布物を取り、GitHub の出す SHA-256 と比べる。"""
    dest.mkdir(parents=True, exist_ok=True)
    files, releases = [], {}
    for repo in (DOWNLOADS_REPO, REPO):
        releases[repo] = release(repo, tag)
        run(["gh", "release", "download", tag, "--repo", repo, "--dir", str(dest), "--clobber"])
        for asset in releases[repo]["assets"]:
            path = dest / asset["name"]
            with path.open("rb") as f:
                got = hashlib.file_digest(f, "sha256").hexdigest()
            check("sha256:" + got == asset.get("digest"), f"受け取った {path.name} の SHA-256 {got[:16]}…")
            if path.suffix.lower() in (".exe", ".msi"):
                files.append(path)
    check(any(p.name == SETUP_EXE for p in files), f"{SETUP_EXE} がある")
    check(any(p.name == "Asteria64.msi" for p in files), "Asteria64.msi がある")
    return files, releases


def publish(tag: str, scanned: dict) -> None:
    """調べた下書きを公開に切り替える。Setup.exe が受け取る MSI を先に出す。"""
    for repo in (DOWNLOADS_REPO, REPO):
        now = release(repo, tag)
        digests = [{a["name"]: a.get("digest") for a in r["assets"]} for r in (scanned[repo], now)]
        if digests[0] != digests[1]:
            raise ValueError(f"{repo} の {tag} が、調べた後に入れ替わっている。調べ直す")
    for repo in (DOWNLOADS_REPO, REPO):
        if not scanned[repo]["isDraft"]:
            print(f"--  {repo} の {tag} は、もう公開されている")
            continue
        latest = "false" if scanned[repo]["isPrerelease"] else "true"
        run(["gh", "release", "edit", tag, "--repo", repo, "--draft=false", f"--latest={latest}"])
        print(f"公開した: {repo} の {tag}")


def main() -> int:
    ap = argparse.ArgumentParser(description="公開する前に、配布物の中身を Microsoft Defender で 1 つずつ調べる")
    ap.add_argument("tag", nargs="?", default="", help="下書き(または公開済み)のリリースのタグ")
    ap.add_argument("--local", nargs="+", default=[], type=pathlib.Path, help="手元の MSI・exe を調べる")
    ap.add_argument("--work", required=True, type=pathlib.Path, help="受け取りと展開に使う、空きが 6 GB ほどあるフォルダー")
    ap.add_argument("--publish", action="store_true", help="全部通ったら、下書きを公開に切り替える")
    args = ap.parse_args()
    if bool(args.tag) == bool(args.local):
        ap.error("タグか --local のどちらか 1 つを渡す")
    if args.publish and not args.tag:
        ap.error("--publish にはタグが要る")
    check = Checks()
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    scanner = find_scanner()
    check_scanner(scanner, work, check)
    if not check.ok:
        print("検査の用意が整っていないので、調べていない")
        return 1
    releases = {}
    if args.tag:
        files, releases = fetch(args.tag, work / args.tag, check)
    else:
        files = [p.resolve() for p in args.local]
    scan(scanner, files, work, check)
    if not check.ok:
        print("通らなかったものがある。公開しない")
        return 1
    print("すべて OK")
    if args.publish:
        publish(args.tag, releases)
    return 0


if __name__ == "__main__":
    sys.exit(main())
