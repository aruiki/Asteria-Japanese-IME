"""公開する前に、配布物の中身を Microsoft Defender で 1 つずつ調べる(#521、docs/adr/0129)。

Setup.exe・MSI と、MSI を展開した中の exe・dll を調べ、1 つでも「脅威なし」と出なければ終了コード 1 で終わる。
公開の実行(.github/workflows/mozc-windows.yml)が、配布物を置く直前に呼ぶ。

使い方: python -X utf8 mozc/tools/scan_release.py --work <空きのあるフォルダー> <MSI か exe> [...]
  手元の PC では、管理者の PowerShell で動かす(調べる場所が Defender の除外に入っていないかは、管理者にしか見られない)。
  --prepare-runner は GitHub の使い捨ての Windows でだけ使える。始めは C:・D: の全体が除外され、常時の保護も止まっているので、
  除外を外して保護を動かし、無害な検査用のファイル(EICAR)を見つけられることまで確かめてから調べる。

- 見つけても、消したり隔離したりはさせない(-DisableRemediation)。ファイルを Microsoft へ送る設定にはしない。
- 検出を避けるために、中身を隠したり、紛らわせたりしない。止まったら、原因を調べて Microsoft に問い合わせる。
- 通っても、利用者の PC で検出されないとは限らない。「!ml」の付く検出は、同じファイルでも PC によって結果が変わる
  (v5.21.0 の mozc_tool.exe は、ここでは脅威なし、利用者の PC と VirusTotal では検出だった)。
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

from check_release import Checks, ps

MAX_DEFINITION_AGE = datetime.timedelta(days=1)
# 無害な検査用の文字列。続けて書くと、このファイル自体がウイルス対策ソフトに止められる。
EICAR = ("X5O!P%@AP[4\\PZX54(P^)7CC)7}$" + "EICAR-STANDARD-", "ANTIVIRUS-TEST-FILE!" + "$H+H*")

PREPARE_RUNNER = r"""
$ErrorActionPreference = 'Stop'
function Wait-Defender {
  foreach ($i in 1..40) {
    if ((Get-Service WinDefend).Status -ne 'Running') { Start-Service WinDefend -ErrorAction SilentlyContinue }
    $s = Get-MpComputerStatus -ErrorAction SilentlyContinue
    if ($s.AntivirusEnabled -and $s.RealTimeProtectionEnabled -and $s.AntivirusSignatureVersion) { return }
    Start-Sleep 5
  }
  throw 'Microsoft Defender が動き出さない'
}
function Set-Protection {
  foreach ($p in @((Get-MpPreference).ExclusionPath)) { if ($p) { Remove-MpPreference -ExclusionPath $p } }
  Set-MpPreference -DisableRealtimeMonitoring $false -DisableArchiveScanning $false -MAPSReporting Advanced -SubmitSamplesConsent NeverSend
}
Set-Protection
Wait-Defender
# 動き出した Defender が自分で更新している間は、更新を頼むと失敗する(0x80070652)。定義が新しいかは、後で check_scanner が見る。
foreach ($i in 1..6) {
  try { Update-MpSignature; break } catch { Write-Host "定義の更新を待つ: $($_.Exception.Message)"; Start-Sleep 15 }
}
# 更新の後、Defender が自分で起動し直すことがある。
Start-Sleep 20
Wait-Defender
Set-Protection
"""


def find_scanner() -> pathlib.Path:
    """新しい版の MpCmdRun.exe。更新で入った版が ProgramData にあれば、それを使う。"""
    base = pathlib.Path(os.environ["ProgramData"]) / "Microsoft/Windows Defender/Platform"
    found = [p for p in base.glob("*/MpCmdRun.exe") if re.match(r"\d", p.parent.name)]
    if found:
        return max(found, key=lambda p: [int(x) for x in re.findall(r"\d+", p.parent.name)])
    return pathlib.Path(os.environ["ProgramFiles"]) / "Windows Defender/MpCmdRun.exe"


def call(cmd) -> tuple[int, str]:
    """終了コードと出力。MpCmdRun は検出でも失敗でも 2 を返すので、文面も見る。"""
    r = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, encoding="utf-8", errors="replace")
    return r.returncode, " ".join((r.stdout + r.stderr).split())


def scan_file(scanner, path: pathlib.Path) -> tuple[int, str]:
    return call([scanner, "-Scan", "-ScanType", "3", "-File", path, "-DisableRemediation"])


def is_clean(code: int, out: str) -> bool:
    """「脅威なし」とはっきり出たときだけ通す。飛ばした・失敗した・読めない出力は通さない。"""
    low = out.lower()
    return code == 0 and "found no threats" in low and "skipped" not in low


def prepare_runner(scanner, work: pathlib.Path, check) -> None:
    """使い捨ての Windows の Defender を動かし、検査が効いていることを確かめる。"""
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("--prepare-runner は Defender の設定を変えるので、GitHub の使い捨ての Windows でだけ使う")
    subprocess.run(["powershell", "-NoProfile", "-Command", PREPARE_RUNNER], check=True)
    sample = work / "eicar.com"
    try:
        sample.write_text("".join(EICAR), encoding="ascii", newline="")
        code, out = scan_file(scanner, sample)
        found = code != 0 and "eicar" in out.lower().replace("eicar.com", "")
    except OSError as e:  # 常時の保護が、書く前や読む前に止めたとき
        found, out = True, str(e)
    check(found, "検査用のファイル(EICAR)を見つけられる" + ("" if found else f"(答え: {out[-300:]})"))
    sample.unlink(missing_ok=True)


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
    _, out = call([scanner, "-CheckExclusion", "-Path", work])
    outside = "is not excluded" in out.lower()
    check(outside, f"調べる場所が Defender の除外に入っていない: {work}"
          + ("" if outside else f"(答え: {out[:160]}。管理者の PowerShell で動かす)"))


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
            try:
                with path.open("rb") as f:
                    sha = hashlib.file_digest(f, "sha256").hexdigest()
            except OSError as e:  # 常時の保護が検出したファイルは、開く前に止められる
                sha = f"読めない({e.strerror})"
            code, out = scan_file(scanner, path)
            clean = is_clean(code, out)
            check(clean, (top.name if path == top else f"{top.name} の {path.name}") + f"  {sha}"
                  + ("" if clean else f"  終了コード {code}: {out[-300:]}"))


def main() -> int:
    ap = argparse.ArgumentParser(description="配布物の中身を Microsoft Defender で 1 つずつ調べる")
    ap.add_argument("files", nargs="+", type=pathlib.Path, help="Setup.exe と MSI")
    ap.add_argument("--work", required=True, type=pathlib.Path, help="展開に使う、空きが 3 GB ほどあるフォルダー")
    ap.add_argument("--prepare-runner", action="store_true", help="GitHub の使い捨ての Windows の Defender を動かす")
    args = ap.parse_args()
    check = Checks()
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    if args.prepare_runner:
        prepare_runner(find_scanner(), work, check)
    scanner = find_scanner()  # 更新で新しい版が入ることがある
    check_scanner(scanner, work, check)
    if not check.ok:
        print("検査の用意が整っていないので、調べていない")
        return 1
    scan(scanner, [p.resolve() for p in args.files], work, check)
    print("すべて OK" if check.ok else "「脅威なし」と出なかったものがある。公開しない")
    return 0 if check.ok else 1


if __name__ == "__main__":
    sys.exit(main())
