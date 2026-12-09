#!/usr/bin/env bash
# 利用者から届いた誤変換の一覧(eval/sets/asteria-user-failures.json)を、辞書だけ・Standard・High で一度に変換し、
# 問題ごとに 1 番目の候補と、正解が候補にあったかを並べる。インストーラーを作らずに直したかを確かめる用。
#
# 使い方: mozc/tools/user_failures.sh <converter_main.exe> [インストール先(モデルのある所)]
#   DATA=<評価セット.json> で別のセット(例: eval/sets/asteria-real-probe-20261208.json)。
#   ALL=1 で正解した問題も出す(既定はどれかで外れた問題だけ)。
#   エンジンを差し替えるときは ASTERIA_ENGINE_DLL=<asteria_engine_ffi.dll を写したもの>。
# 結果は $OUT(既定 ${TMPDIR:-/tmp}/asteria-user-failures)に <名前>.json で残す。
#
# AI のエンジンは読み込みに数秒かかり、その間の変換は AI を通らない。先頭に準備運動の文を足して、
# 読み込みが終わってから問題を解く(準備運動は結果から除く。2026-12-08、これがないと先頭の数問は AI なしの結果だった)。
set -u
cd "$(dirname "$0")/../.."
M="$1"
I="${2:-C:/Program Files (x86)/Asteria}"
D="${DATA:-eval/sets/asteria-user-failures.json}"
OUT="${OUT:-${TMPDIR:-/tmp}/asteria-user-failures}"
mkdir -p "$OUT/empty"
export PYTHONIOENCODING=utf-8 KOTORI_LM_PRELOAD=0
python - "$D" "$OUT/data.json" <<'PY'
import json, sys
warm = ["きょうはいいてんきですね", "かいぎのじかんをへんこうします", "あしたのあさにでんわします",
        "しりょうをおくりました", "ありがとうございました", "おてすうをおかけします"] * 4
items = [{"index": f"warm-{i}", "domain": "warm", "context_text": "", "input": r,
          "expected_output": ["-"]} for i, r in enumerate(warm)]
items += json.load(open(sys.argv[1], encoding="utf-8"))
json.dump(items, open(sys.argv[2], "w", encoding="utf-8"), ensure_ascii=False)
PY
run() {
  local name=$1
  shift
  env "$@" python mozc/eval_baseline.py --context --data "$OUT/data.json" --out "$OUT/$name.json" "$M" >/dev/null \
    || echo "$name: 失敗"
}
run 辞書だけ KOTORI_RUNTIME_DIR="$OUT/empty" KOTORI_MODEL_DIR="$OUT/empty"
run Standard KOTORI_RUNTIME_DIR="$I" KOTORI_MODEL_DIR="$I"
run High KOTORI_RUNTIME_DIR="$I" KOTORI_MODEL_DIR="$I" KOTORI_LM_K=16 KOTORI_LM_BEAMS=8 KOTORI_LM_LLM_TOP=32
python - "$OUT" "${ALL:-0}" <<'PY'
import json, sys
from pathlib import Path
out, show_all = Path(sys.argv[1]), sys.argv[2] == "1"
names = ["辞書だけ", "Standard", "High"]
runs = {n: [r for r in json.loads((out / f"{n}.json").read_text(encoding="utf-8")) if r["domain"] != "warm"]
        for n in names}
for n in names:
    print(f"{n}: {sum(r['ok'] for r in runs[n])}/{len(runs[n])}")
print()
mark = lambda r: "○" if r["ok"] else ("△" if r["candidate_coverage"] else "×")
for i, base in enumerate(runs[names[0]]):
    rows = [runs[n][i] for n in names]
    if show_all or not all(r["ok"] for r in rows):
        cells = "  ".join(f"{n} {r['top1']}{mark(r)}" for n, r in zip(names, rows))
        print(f"{base['input']} → {' / '.join(base['expected'])}  |  {cells}")
print("\n○ 正解  △ 正解は候補にある  × 正解が候補にない")
# 失敗の種類(カード 99)。辞書だけと Standard で分ける。遅さはここでは測らない(space_latency.py)。
kinds = {"辞書にない": 0, "AI の上書き": 0, "候補にあるが選ばない": 0}
for d, s in zip(runs["辞書だけ"], runs["Standard"]):
    if s["ok"]:
        continue
    if d["ok"]:
        kinds["AI の上書き"] += 1
    elif s["candidate_coverage"] or d["candidate_coverage"]:
        kinds["候補にあるが選ばない"] += 1
    else:
        kinds["辞書にない"] += 1
print("Standard の失敗: " + "  ".join(f"{k} {v}" for k, v in kinds.items()))
PY
