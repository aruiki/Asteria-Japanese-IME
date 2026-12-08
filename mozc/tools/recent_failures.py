"""設定「誤変換の報告」の記録から、普段の入力で外れた変換を評価セットの形にする(カード 99)。

1 番目の候補から選び直して確定した変換(誤変換の印)を、読み・前の文・確定した語の問題にする。
何度実行しても、前に作った一覧に足していく(同じ読み・前の文・確定した語は 1 問にする)。
記録は直近の 20 件と、選び直した変換を 300 件まで残すので、数日ごとに実行すれば取りこぼさない。

出力は利用者の入力そのものなので、リポジトリに入れない場所(既定 eval/local/、.gitignore 済み)に置く。
評価セットへ足すのは、利用者が了承した問題だけにする。

使い方:
  python -X utf8 mozc/tools/recent_failures.py [記録のファイル] [--out eval/local/user-failures.json] [--all]
    記録のファイルを省くと、この PC の %USERPROFILE%/AppData/LocalLow/Asteria/asteria_recent_conversions.txt。
    設定画面で書き出した JSON も読める。--all で 1 番目のまま確定した変換も入れる。
  DATA=eval/local/user-failures.json bash mozc/tools/user_failures.sh <converter_main.exe>
    で、辞書だけ・Standard・High の 1 番目と、失敗の種類ごとの数を出す。
"""
import argparse
import base64
import binascii
import json
import os
import sys
from pathlib import Path

DEFAULT_RECORD = Path(os.environ.get("USERPROFILE", "~")).expanduser() / "AppData/LocalLow/Asteria/asteria_recent_conversions.txt"
DEFAULT_OUT = Path(__file__).resolve().parents[2] / "eval" / "local" / "user-failures.json"


def parse_record(text):
    """変換サーバーの記録(1 行 1 件、タブ区切り、文字は base64)か、設定画面で書き出した JSON を読む。"""
    if text.lstrip().startswith("{"):
        return [{"time": e.get("time", ""), "first_kept": bool(e.get("firstKept")),
                 "reading": e.get("reading", ""), "committed": e.get("committed", ""),
                 "preceding": e.get("preceding", ""), "candidates": list(e.get("candidates", []))}
                for e in json.loads(text).get("entries", [])]
    entries = []
    for line in text.splitlines():
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) < 5:
            continue
        try:
            decoded = [base64.b64decode(f, validate=True).decode("utf-8") for f in fields[2:]]
        except (binascii.Error, UnicodeDecodeError):
            continue
        entries.append({"time": fields[0], "first_kept": fields[1] == "1", "reading": decoded[0],
                        "committed": decoded[1], "preceding": decoded[2], "candidates": decoded[3:]})
    return entries


def last_line(text):
    """評価器は前の文に改行・タブを許さないので、最後の空でない行だけを前の文にする。"""
    lines = [s for s in text.replace("\r", "\n").replace("\0", "").split("\n") if s.strip()]
    return lines[-1].replace("\t", " ") if lines else ""


def merge(existing, entries, include_kept=False):
    """前に作った一覧(評価セットの形)に、記録の変換を足す。足した数を返す。"""
    seen = {(q["input"], q["context_text"], q["expected_output"][0]) for q in existing}
    used = {q["index"] for q in existing}
    added = 0
    for e in entries:
        if (e["first_kept"] and not include_kept) or not e["reading"] or not e["committed"]:
            continue
        if any(c in e["reading"] for c in "\r\n\t\0"):
            continue
        key = (e["reading"], last_line(e["preceding"]), e["committed"])
        if key in seen:
            continue
        seen.add(key)
        n = len(used) + 1
        while f"local-{n:04d}" in used:
            n += 1
        used.add(f"local-{n:04d}")
        existing.append({"index": f"local-{n:04d}", "domain": "local", "context_text": key[1],
                         "input": e["reading"], "expected_output": [e["committed"]],
                         "time": e["time"], "first_candidates": e["candidates"][:5]})
        added += 1
    return added


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("record", nargs="?", type=Path, default=DEFAULT_RECORD)
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT)
    ap.add_argument("--all", action="store_true", help="1 番目のまま確定した変換も入れる")
    args = ap.parse_args()
    if not args.record.is_file():
        sys.exit(f"記録がない: {args.record}(設定「プライバシー → 誤変換の報告」をオンにして使う)")
    entries = parse_record(args.record.read_text(encoding="utf-8"))
    existing = json.loads(args.out.read_text(encoding="utf-8")) if args.out.is_file() else []
    added = merge(existing, entries, args.all)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(existing, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    corrected = sum(not e["first_kept"] for e in entries)
    print(f"記録 {len(entries)} 件(選び直し {corrected} 件)から {added} 問を足した。一覧は {len(existing)} 問: {args.out}")


if __name__ == "__main__":
    main()
