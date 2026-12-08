#!/usr/bin/env bash
# 利用者から届いた誤変換の一覧(eval/sets/asteria-user-failures.json)を、辞書だけ・Standard・High で一度に変換し、
# 問題ごとに 1 番目の候補と、正解が候補にあったかを並べる。インストーラーを作らずに直したかを確かめる用。
#
# 使い方: mozc/tools/user_failures.sh <converter_main.exe> [インストール先(モデルのある所)]
# 結果は $OUT(既定 ${TMPDIR:-/tmp}/asteria-user-failures)に <名前>.json で残す。
set -u
cd "$(dirname "$0")/../.."
M="$1"
I="${2:-C:/Program Files (x86)/Asteria}"
D="${DATA:-eval/sets/asteria-user-failures.json}"
OUT="${OUT:-${TMPDIR:-/tmp}/asteria-user-failures}"
mkdir -p "$OUT/empty"
export PYTHONIOENCODING=utf-8 KOTORI_LM_PRELOAD=0
run() {
  local name=$1
  shift
  env "$@" python mozc/eval_baseline.py --context --data "$D" --out "$OUT/$name.json" "$M" | head -1 | sed "s/^/$name: /"
}
run 辞書だけ KOTORI_RUNTIME_DIR="$OUT/empty" KOTORI_MODEL_DIR="$OUT/empty"
run Standard KOTORI_RUNTIME_DIR="$I" KOTORI_MODEL_DIR="$I"
run High KOTORI_RUNTIME_DIR="$I" KOTORI_MODEL_DIR="$I" KOTORI_LM_K=16 KOTORI_LM_BEAMS=8 KOTORI_LM_LLM_TOP=32
python - "$OUT" <<'PY'
import json, sys
from pathlib import Path
out = Path(sys.argv[1])
names = ["辞書だけ", "Standard", "High"]
runs = {n: json.loads((out / f"{n}.json").read_text(encoding="utf-8")) for n in names}
print()
for i, base in enumerate(runs[names[0]]):
    print(f"{base['index']}  {base['input']} → 正解 {' / '.join(base['expected'])}")
    for n in names:
        r = runs[n][i]
        mark = "○" if r["ok"] else ("△ 候補にはある" if r["candidate_coverage"] else "× 候補にない")
        print(f"    {n:<8} {r['top1']}  {mark}")
PY
