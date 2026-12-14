"""内蔵 GPU だけのノート PC で、AI を CPU で動かすときと内蔵 GPU で動かすときを比べる(docs/adr/0078、2026-12-11)。

内蔵 GPU の設定(asteria_use_integrated_gpu)はは 2026-12-14 に既定をオンにした(実機は未検証)。このスクリプトを
ノートで流し、速さ(Space から候補が出るまで)と正解数、実際に使った機器を 1 つの JSON にまとめる。

製品と同じ変換の処理(session_handler_main)を一時的なプロファイルで動かすので、利用者の設定と学習には触らない。
モデルと llama.cpp の DLL は導入済みの Asteria のものを使う(Asteria を入れておく)。

使い方(ノートで、リポジトリの直下から):
  python mozc/tools/notebook_igpu_check.py --exe <session_handler_main.exe> --out <出力フォルダ> [--n 文の数]
  session_handler_main は setup_mozc_tree.ps1 -Snapshot で作った D:\\dev\\bins\\<名前>\\session\\ にある。
"""
from __future__ import annotations

import argparse
import json
import platform
import re
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
import asteria_paths  # noqa: E402


def gpus() -> list[dict]:
    """Windows が認識している画面の機器(名前・ドライバーの版・専用メモリ)。"""
    script = ("Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,AdapterRAM | "
              "ConvertTo-Json -Compress")
    try:
        out = subprocess.run(["powershell", "-NoProfile", "-Command", script], capture_output=True,
                             text=True, timeout=60).stdout.strip()
        data = json.loads(out) if out else []
        return data if isinstance(data, list) else [data]
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return []


def status_fields(path: Path) -> dict:
    fields = {}
    if path.is_file():
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            if "=" in line:
                k, v = line.split("=", 1)
                fields[k.strip()] = v.strip()
    return fields


def run(name: str, args, extra: list[str]) -> dict:
    out = args.out / f"{name}.json"
    cmd = [sys.executable, "-X", "utf8", str(HERE / "session_eval.py"), str(args.exe), "--data", str(args.data),
           "--out", str(out), "--models", str(args.models), "--ai-state", "zenz,llm", "--key-interval", "120", "--space-gap", "150"]
    if args.n:
        cmd += ["--n", str(args.n)]
    cmd += extra
    print(f"== {name}: {' '.join(cmd[3:])}", flush=True)
    started = time.monotonic()
    p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    (args.out / f"{name}.log").write_text(p.stdout + "\n--- stderr\n" + p.stderr, encoding="utf-8")
    result = dict(name=name, exit=p.returncode, seconds=round(time.monotonic() - started, 1))
    if p.returncode != 0 or not out.is_file():
        result["error"] = (p.stderr or p.stdout)[-2000:]
        print(f"   失敗(exit {p.returncode})。{name}.log を見る", flush=True)
        return result
    rows = [r for r in json.loads(out.read_text(encoding="utf-8")) if not r.get("skipped")]
    times = sorted(r["space_to_candidate_ms"] for r in rows)
    status = status_fields(Path(str(out) + ".ai_status.txt"))
    result.update(
        correct=sum(r["ok"] for r in rows), total=len(rows),
        space_ms_median=times[len(times) // 2] if times else None,
        space_ms_p95=times[max(0, -(-len(times) * 95 // 100) - 1)] if times else None,
        space_ms_max=times[-1] if times else None,
        ai_state=status.get("state"), device=status.get("device"), zenz=status.get("zenz"),
        stats=status.get("stats"))
    print(f"   正解 {result['correct']}/{result['total']}、Space→候補 中央値 {result['space_ms_median']:.0f} ms、"
          f"p95 {result['space_ms_p95']:.0f} ms、最大 {result['space_ms_max']:.0f} ms、機器: {result['device']}",
          flush=True)
    return result


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", type=Path, required=True, help="session_handler_main.exe")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--data", type=Path, default=ROOT / "eval" / "sets" / "asteria-daily.json")
    ap.add_argument("--n", type=int, default=40, help="文の数(0 で全部)")
    ap.add_argument("--models", type=Path, default=asteria_paths.install_dir(),
                    help="モデルと llama.cpp の DLL のある所(既定は導入済みの Asteria)")
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    report = dict(machine=platform.platform(), cpu=platform.processor(), gpus=gpus(), runs=[])
    print("この PC の画面の機器:", ", ".join(g.get("Name", "?") for g in report["gpus"]) or "(読めない)", flush=True)
    # 1. 今の既定(CPU の Low)。2. 内蔵 GPU をオン(製品の設定と同じ項目を一時的なプロファイルにだけ入れる)。
    report["runs"].append(run("cpu", args, ["KOTORI_LM_DEVICE=cpu"]))
    report["runs"].append(run("igpu", args, ["--config", "asteria_use_integrated_gpu=true"]))
    cpu, igpu = report["runs"]
    used_igpu = bool(igpu.get("device")) and not re.search(r"\bcpu\b", igpu.get("device", ""), re.I)
    report["igpu_used"] = used_igpu
    (args.out / "notebook_igpu_check.json").write_text(json.dumps(report, ensure_ascii=False, indent=1),
                                                     encoding="utf-8")
    print()
    if not used_igpu:
        print(f"内蔵 GPU は使われなかった(機器: {igpu.get('device')})。igpu.log を見る。", flush=True)
    elif cpu.get("space_ms_median") and igpu.get("space_ms_median"):
        print(f"内蔵 GPU の設定をオンにした回({igpu['device']}): 中央値 {igpu['space_ms_median']:.0f} ms(CPU {cpu['space_ms_median']:.0f} ms)、"
              f"正解 {igpu['correct']}/{igpu['total']}(CPU {cpu['correct']}/{cpu['total']})", flush=True)
    print(f"まとめ: {args.out / 'notebook_igpu_check.json'}")


if __name__ == "__main__":
    main()
