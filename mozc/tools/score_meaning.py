"""意味の違う字になった文だけを数える(eval/sets/make_nasty.py・make_homophone_hard.py の問題、session_eval.py の結果)。

文が正解と違っていても、「子ども」と「子供」、「3 日」と「三日」のような書き方の違いは間違いに数えない。数えるのは、問う語
(target)の所に、漢字の別の語が出たときだけ。仮名のまま出た語は別に数える。問う語のほかの所の違いは一覧に出す(目で見る)。

使い方: python mozc/tools/score_meaning.py <問題.json> <結果.json> [<比べる結果.json>] [--list] [--others]
"""
import argparse
import collections
import difflib
import json
import re
import sys

KANJI = re.compile(r"[\u4e00-\u9fff々]")
END = "。．.！？!?"


def spans(item):
    """問う語の位置(1 つめの正解の中)。問題を作るときに書いてあればそれを、なければ前から順に探す。"""
    if item.get("target_at"):
        return [tuple(s) for s in item["target_at"]]
    out, at = [], 0
    targets = item["target"] if isinstance(item["target"], list) else [item["target"]]
    for word in targets:
        start = item["expected_output"][0].index(word, at)
        at = start + len(word)
        out.append((start, at))
    return out


def pieces(text):
    """漢字の続きと、それ以外の 1 字ずつに分ける。同じ漢字を含む別の語(講師と格子)を取り違えないように、語のまま比べる。"""
    return re.findall(r"[\u4e00-\u9fff々]+|.", text, re.S)


def written_at(expected, top, start, end):
    """正解の [start, end) に当たる、出た文の字。違う所にかかっていれば、その違いの全体を返す。"""
    a, b = pieces(expected), pieces(top)
    at_a, at_b = [0], [0]
    for part, at in ((a, at_a), (b, at_b)):
        for word in part:
            at.append(at[-1] + len(word))
    out = ""
    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        s, e, left, right = at_a[i1], at_a[i2], at_b[j1], at_b[j2]
        if e <= start or s >= end:
            continue
        lo, hi = max(s, start), min(e, end)
        block = top[left:right]
        if tag == "equal" or e - s == right - left:
            out += block[lo - s:hi - s]
        elif block.startswith(expected[s:hi]) and lo == start or block.endswith(expected[lo:e]) and hi == end:
            out += expected[lo:hi]
        else:
            out += block
    return out


def judge(item, top):
    """("正解" | "意味" | "仮名" | "ほか" | "なし", 違った語の一覧)"""
    top = (top or "").rstrip(END)
    if not top:
        return "なし", []
    expected = [e.rstrip(END) for e in item["expected_output"]]
    if top in expected:
        return "正解", []
    # いちばん近い正解と比べる(答えが 2 通りの問題や、別の書き方を許す問題がある)。
    wrong, kana = [], []
    base = expected[0]
    for start, end in spans(item):
        word = base[start:end]
        got = written_at(base, top, start, end)
        if got == word or any(got and got == e[start:end] for e in expected if len(e) == len(base)):
            continue
        (wrong if KANJI.search(got) else kana).append((word, got))
    if wrong:
        # ほかの正解の形になっているだけなら、意味の違いではない。
        near = max(expected, key=lambda e: difflib.SequenceMatcher(None, e, top, autojunk=False).ratio())
        if near != base and all(got in near for _, got in wrong):
            wrong = []
    return ("意味", wrong) if wrong else ("仮名", kana) if kana else ("ほか", [])


def load(path):
    return {r["index"]: r.get("top1") for r in json.load(open(path, encoding="utf-8"))}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("data")
    ap.add_argument("results", nargs="+")
    ap.add_argument("--list", action="store_true", help="意味の違う字になった文を全部出す(2 つ目の結果を渡すと、変わった文だけ)")
    ap.add_argument("--others", action="store_true", help="問う語のほかで違った文も出す")
    args = ap.parse_args()
    items = json.load(open(args.data, encoding="utf-8"))
    runs = [load(p) for p in args.results]
    kinds = list(dict.fromkeys(i["domain"] for i in items))
    judged = []
    for path, run in zip(args.results, runs):
        got = {i["index"]: judge(i, run.get(i["index"])) for i in items}
        judged.append(got)
        total = collections.Counter(v[0] for v in got.values())
        print(f"{path}: 正解 {total['正解']}/{len(items)}、意味の違う字 {total['意味']}、仮名のまま {total['仮名']}、"
              f"ほかの違い {total['ほか']}、答えなし {total['なし']}")
        for kind in kinds:
            part = collections.Counter(got[i["index"]][0] for i in items if i["domain"] == kind)
            print(f"    {kind}: {sum(part.values())} 問、意味の違う字 {part['意味']}")
    show = {"意味"} | ({"ほか", "仮名"} if args.others else set())
    for item in items:
        k = item["index"]
        results = [j[k] for j in judged]
        changed = len(runs) > 1 and results[0] != results[-1]
        if (changed if len(runs) > 1 else args.list) and any(r[0] in show for r in results):
            words = " ".join(f"{a}→{b}" for r in results for a, b in r[1])
            print(f"{k} [{item['domain']}] {item['expected_output'][0]}")
            for run, r in zip(runs, results):
                print(f"      {r[0]}: {run.get(k)}  {words if r[0] == '意味' else ''}")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
