"""GPU のない PC での変換を、本物の IME に打って測る(エンジンの DLL を差し替えて前後を比べる)。

  python mozc/tools/cpu_engine_bench.py --msi Asteria64.msi --mitsume AsteriaMitsume64.msi --out <フォルダ> \\
      --sets セット.json ... [--engine asteria_engine_ffi.dll] [--each 100]

使い捨ての Windows でだけ動く(app_matrix.py と同じ)。結果は <out>/bench.json(1 問ずつの答えと、Space から候補までの ms)。
"""
import argparse
import csv
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[1] / "eval" / "imebench")]
import app_matrix as am  # noqa: E402
from imebench import to_romaji  # noqa: E402

INSTALL = Path(r"C:\Program Files (x86)\Asteria")


def put_parts(folder):
    """変換サーバーを止め、folder のファイルを導入先の同じ名前のものと入れ替える。"""
    # 変換サーバーのファイルは、起動を速くするサービスが開いたままにしている。
    am.run(["powershell", "-NoProfile", "-Command",
            "Get-CimInstance Win32_Service | Where-Object PathName -like '*Asteria*' | ForEach-Object { Stop-Service -Name $_.Name -Force }"])
    for f in folder.iterdir():
        assert (INSTALL / f.name).is_file(), f"差し替える先がない: {f.name}"
        for left in range(20, -1, -1):
            subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
            try:
                shutil.copyfile(f, INSTALL / f.name)
                break
            except PermissionError:
                if not left:
                    raise
                time.sleep(0.5)
        assert (INSTALL / f.name).read_bytes() == f.read_bytes()
        print(f"差し替えた: {f} {f.stat().st_size}", flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--msi", type=Path, required=True)
    ap.add_argument("--mitsume", type=Path, required=True)
    ap.add_argument("--new-msi", type=Path, help="比べる新しい版。変換サーバーとエンジンの DLL だけを取り出して使う")
    ap.add_argument("--engine", type=Path, help="差し替える DLL。付けなければ公開版のまま")
    ap.add_argument("--sets", type=Path, nargs="+", required=True)
    ap.add_argument("--each", type=int, default=100, help="1 セットから試す問の数(均等に選ぶ)")
    ap.add_argument("--gap", type=int, default=35, help="キーの間隔(ms)")
    ap.add_argument("--pause", type=int, nargs="+", default=[0], help="打ち終えてから Space までの間(ms)。複数なら順に使う")
    ap.add_argument("--env", action="append", default=[], help="変換サーバーに渡す環境変数(名前=値)")
    ap.add_argument("--variant", action="append", default=[], help="同じ機械で続けて測る設定(名前[@部品のフォルダ]:環境変数=値,…)")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    if not am.disposable():
        raise SystemExit("キーを送るので、使い捨ての Windows でだけ動かす")
    os.environ["ASTERIA_DISPOSABLE_WINDOWS"] = "1"
    os.environ.update(e.split("=", 1) for e in args.env)  # 変換サーバーは、入力する窓から起動されて引き継ぐ。
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    am.prepare(args.msi.resolve(), out)
    am.run(["msiexec", "/i", str(args.mitsume.resolve()), "/qn", "/norestart"], ok=(0, 3010), timeout=900)
    subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
    if args.new_msi:  # out/old に公開版、out/new に新しい版の部品を並べる。
        am.run(["msiexec", "/a", str(args.new_msi.resolve()), "/qn", f"TARGETDIR={out / 'extracted'}"], timeout=900)
        for name in ("mozc_server.exe", "asteria_engine.dll"):
            found = list((out / "extracted").rglob(name))
            assert len(found) == 1, (name, found)
            for folder, src in (("old", INSTALL / name), ("new", found[0])):
                (out / folder).mkdir(exist_ok=True)
                shutil.copyfile(src, out / folder / name)
            print(f"{name}: 前と{'同じ' if (out / 'old' / name).read_bytes() == found[0].read_bytes() else '違う'}", flush=True)
    if args.engine:
        time.sleep(1)
        shutil.copyfile(args.engine, INSTALL / "asteria_engine.dll")
    csc = Path(os.environ["WINDIR"]) / "Microsoft.NET/Framework64/v4.0.30319/csc.exe"
    probe = out / "LatencyProbe.exe"
    am.run([str(csc), "/nologo", "/platform:x64", "/target:winexe", "/r:System.Windows.Forms.dll", "/r:System.Drawing.dll",
            f"/out:{probe}", str(HERE.parents[1] / "eval/imebench/LatencyProbe.cs")])
    asked, lines = {}, ["w0\tkyouhaiitennkidesune\t60\t0\t20000", "w1\tyorosikuonegaisimasu\t60\t0\t3000"]
    for path in args.sets:
        items = json.loads(path.read_text(encoding="utf-8"))
        # 配列の違う記号のキーを避ける。かなと「、。ー」だけの問を、均等に選ぶ。
        items = [(it, to_romaji(it["input"])) for it in items]
        items = [(it, r) for it, r in items if r and re.fullmatch(r"[a-z,.-]+", r)]
        step = max(1, len(items) // args.each)
        for i, (it, romaji) in enumerate(items[::step][: args.each]):
            key = f"{path.stem}#{i}"
            asked[key] = it["expected_output"]
            lines.append(f"{key}\t{romaji}\t{args.gap}\t{args.pause[len(asked) % len(args.pause)]}\t150")
    (out / "in.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8")
    logs = Path(os.environ["USERPROFILE"]) / "AppData/LocalLow/Asteria"
    for variant in args.variant or ["bench:"]:
        name, _, env = variant.partition(":")
        name, _, parts = name.partition("@")
        env = dict(e.split("=", 1) for e in env.split(",") if e)
        # 前の設定のサーバーを止める。次のサーバーは、入力する窓から起動されて環境変数を引き継ぐ。
        subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
        time.sleep(1)
        if parts:
            put_parts(out / parts)
        for f in logs.glob("engine-trace.txt"):
            f.unlink()
        started = time.monotonic()
        subprocess.run([str(probe), am.CLSID, am.PROFILE, str(out / "in.tsv"), str(out / f"{name}.tsv")],
                       timeout=3000, check=True, env=dict(os.environ, **env))
        error = out / f"{name}.tsv.error.txt"
        if error.is_file():
            raise SystemExit(error.read_text(encoding="utf-8"))
        with open(out / f"{name}.tsv", encoding="utf-8", newline="") as f:
            rows = [dict(r, expected=asked[r["id"]], ok=r["shown"] in asked[r["id"]])
                    for r in csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE) if r["id"] in asked]
        for f in logs.glob("*.txt") if logs.is_dir() else []:
            shutil.copyfile(f, out / f"{name}-log-{f.name}")
        waits = sorted(float(r["settled_ms"]) for r in rows if float(r["settled_ms"]) >= 0)
        print(f"{name}: {len(rows)} 問、正解 {sum(r['ok'] for r in rows)}、待ち 中央 {waits[len(waits) // 2]:.0f} ms・"
              f"95% {waits[int(len(waits) * .95)]:.0f} ms・1 秒以上 {sum(w >= 1000 for w in waits)}"
              f"({time.monotonic() - started:.0f} 秒)", flush=True)
        (out / f"{name}.json").write_text(json.dumps(rows, ensure_ascii=False, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
