#!/usr/bin/env python3
"""意地悪な文の問題(asteria-nasty-{dev,judge}-*.json)を作る(2026-12-26)。

元の文は nasty/*.txt(本プロジェクトで作成。AI が、変換の結果を見る前に書いた)。書き方は homophone-hard と同じで、{ } が問う語。
型だけが違う。どれも、よく一緒に出る語の組み合わせだけを頼りにすると外れる。

  f うその手がかり: 近くの語が、別の字を指している({橋}のたもとのそば屋で)
  u ふつうはない組み合わせ: 字は文の中の言葉で決まるが、よく一緒に出る言葉ではない({花器}に花を植えた)
  r 同じ読みの別の語が 1 文に 2 つ以上
  w 有名な引っかけ・早口言葉
  b 書類・契約書・仕事のメールの言い回し
  t 答えが 2 通り以上(どれも正解)。「文 = 別の文」と書く

読みの確かめ方も同じ(Sudachi と UniDic で一致したものだけを使う)。開発用と判定用は、読みのハッシュで組ごとに 2 対 1 に分ける。
判定用は調整に使わない。文末の「。」のあり・なしは、測る道具(mozc/tools/consistency_check.py)の側で両方試す。

使い方(sudachipy sudachidict_core fugashi unidic-lite を入れた Python で):
  python eval/sets/make_nasty.py --check                          # 直すところを出すだけ
  python eval/sets/make_nasty.py --out eval/sets --date 20261226
"""
import argparse
import collections
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_homophone_hard as base  # noqa: E402

SOURCE = Path(__file__).resolve().parent / "nasty"
TYPES = {"f": "うその手がかり", "u": "ふつうはない組み合わせ", "r": "同じ読みの別の語", "w": "有名な引っかけ",
         "b": "書類", "t": "答えが 2 通り"}


def parse(path):
    group, words = None, []
    for no, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("@"):
            group, *words = line[1:].split()
            continue
        kind, body = line.split(" ", 1)
        if kind not in TYPES or group is None:
            raise SystemExit(f"{path.name}:{no}: 形が違う: {line}")
        sentence, *others = [part.strip() for part in body.split(" = ")]
        if (kind == "t") != bool(others):
            raise SystemExit(f"{path.name}:{no}: 型 t と別の文が合わない: {line}")
        yield f"{path.name}:{no}", group, words, kind, sentence, others


def plain(marked):
    """[語:よみ] を外した文と、読みの指定。"""
    text, fixed, at = "", [], 0
    for m in base.MARK.finditer(marked):
        text += marked[at:m.start()] + m.group(4)
        fixed.append((len(text) - len(m.group(4)), len(text), m.group(5)))
        at = m.end()
    return text + marked[at:], fixed


def split_of(group):
    """読みのハッシュで分ける。問題を足しても、前からある読みの行き先は変わらない。"""
    return "judge" if hashlib.sha256(("asteria-nasty:" + group).encode()).digest()[0] % 3 == 0 else "dev"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--words", action="store_true", help="辞書の読みをそのまま使った語を出す(目で確かめる)")
    ap.add_argument("--out", type=Path)
    ap.add_argument("--date", default="20261226")
    args = ap.parse_args()
    # 型の名前だけを差し替えて、読みの付け方と確かめ方は同じものを使う。
    base.TYPES.update(TYPES)
    readers = base.Readers()
    items, bad, seen = [], 0, {}
    for path in sorted(SOURCE.glob("*.txt")):
        for where, group, words, kind, sentence, others in parse(path):
            item, notes = base.build(readers, group, words, kind, "", sentence)
            for other in others if item else []:
                # 別の文は、読みが同じことだけを確かめる(どちらかの辞書で同じになればよい)。[語:よみ] で読みを書ける。
                text, fixed = plain(other)
                if item["input"] not in [base.reading_with_fixed(s, text, fixed) for s in readers.spans(text)]:
                    notes.append(f"別の文の読みが違う: {text}")
                item["expected_output"].append(text)
            if item and item["input"] in seen:
                notes.append(f"同じ問題がある: {seen[item['input']]}")
            if notes:
                bad += 1
                print(f"{where}: {sentence}\n    " + "\n    ".join(notes))
                continue
            seen[item["input"]] = where
            items.append(item)
    sizes = collections.Counter(split_of(i["group"]) for i in items)
    print(f"使える {len(items)} 問(開発用 {sizes['dev']}・判定用 {sizes['judge']})。直すもの {bad} 問。型: "
          f"{dict(collections.Counter((split_of(i['group']), i['domain']) for i in items))}", file=sys.stderr)
    if args.words:
        print(" ".join(f"{w}={k}" for w, k in sorted(readers.used, key=lambda x: x[1])))
    if args.check or args.words:
        return
    if bad:
        raise SystemExit("直すものが残っている(--check で一覧)")
    for name in ("dev", "judge"):
        rows = [i for i in items if split_of(i["group"]) == name]
        for n, row in enumerate(rows, 1):
            row["index"] = f"na-{name}-{n:04d}"
        path = args.out / f"asteria-nasty-{name}-{args.date}.json"
        path.write_text(json.dumps(rows, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
        print(f"{path}: {len(rows)} 問")


if __name__ == "__main__":
    main()
