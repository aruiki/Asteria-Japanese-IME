"""かな入力の打ち間違いのセットを作る(docs/adr/0126)。

ほかのセットの文を、JIS 配列のかな入力で 1 か所だけ(late2 は 2 か所)打ち間違えた形にする。乱数の種を決めてあるので、同じものが
できる。`kana` は打ったキーのかな(濁点は前の字と分けたまま)。session_eval.py --kana で測る。

使い方: python eval/sets/make_kana_typo.py <出力.json> <元のセット.json>... [--seed 497] [--n 600]
"""
import argparse
import json
from pathlib import Path
import random
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "mozc" / "tools"))
import kana_keys  # noqa: E402

# 種類と割合。late: Shift が遅れた(ょ→よ、。→る)。late2: それが 2 か所。held: 隣の字まで Shift がかかった。
# near: 隣のキー。omit: 打ち抜け。extra: 2 度打ち。swap: 隣どうしの入れ替え。
KINDS = dict(late=45, late2=10, held=10, near=10, omit=10, extra=5, swap=10)


def toggle(strokes, i):
    row, col, shift = strokes[i]
    return strokes[:i] + [(row, col, not shift)] + strokes[i + 1:]


def shiftable(stroke):
    _, _, plain, shifted = kana_keys.ROWS[stroke[0]][stroke[1]]
    return plain != shifted


def slip(strokes, kind, rng):
    shifted = [i for i, s in enumerate(strokes) if s[2]]
    if kind in ("late", "late2"):
        need = 2 if kind == "late2" else 1
        if len(shifted) < need:
            return None
        for i in rng.sample(shifted, need):
            strokes = toggle(strokes, i)
        return strokes
    if kind == "held":
        beside = sorted({k for i in shifted for k in (i - 1, i + 1) if 0 <= k < len(strokes)
                         and not strokes[k][2] and shiftable(strokes[k])})
        return toggle(strokes, rng.choice(beside)) if beside else None
    i = rng.randrange(len(strokes))
    if kind == "near":
        row, col = rng.choice(kana_keys.neighbors(*strokes[i][:2]))
        return strokes[:i] + [(row, col, strokes[i][2])] + strokes[i + 1:]
    if kind == "omit":
        return strokes[:i] + strokes[i + 1:]
    if kind == "extra":
        return strokes[:i] + [strokes[i]] + strokes[i:]
    if i + 1 == len(strokes) or strokes[i] == strokes[i + 1]:
        return None
    return strokes[:i] + [strokes[i + 1], strokes[i]] + strokes[i + 2:]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("out", type=Path)
    ap.add_argument("sets", type=Path, nargs="+")
    ap.add_argument("--seed", type=int, default=497)
    ap.add_argument("--n", type=int, default=600)
    args = ap.parse_args()
    rng = random.Random(args.seed)
    items = [it for p in args.sets for it in json.loads(p.read_text(encoding="utf-8"))]
    rng.shuffle(items)
    out = []
    for it in items:
        if len(out) == args.n:
            break
        strokes = kana_keys.strokes(it["input"])
        if not strokes or len(strokes) < 4:
            continue
        kind = rng.choices(list(KINDS), KINDS.values())[0]
        typed = slip(strokes, kind, rng)
        if typed is None:
            continue
        out.append(dict(index=it["index"], context_text=it.get("context_text", ""), input=it["input"],
                        kana=kana_keys.kana(typed), expected_output=it["expected_output"], typo=kind))
    args.out.write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(len(out), {k: sum(o["typo"] == k for o in out) for k in KINDS})


if __name__ == "__main__":
    main()
