#!/usr/bin/env python3
"""文を文節ごとに区切って打つ人の問題(asteria-bunsetsu-*.json)を、いまある文の問題から作る(2026-12-23、カード 101)。

変換は、文を最後まで打ってから押す人と、文節ごとに押す人がいる。いままでの問題は前者だけだった。ここでは 1 文を文節に切り、
前の文節までを「前の文」(context_text)、その文節の読みを問題にする。

- 文節は Sudachi の語から作る(自立語に、続く助詞・助動詞・接尾辞・補助動詞を付ける。句読点はその文節に付ける)。
- 語の読みをつないだものが、元の問題の読みと同じ文だけを使う(読みを推測しない)。
- かなだけの文節は使わない。同じ「前の文と読み」は 1 つだけ使う。
- 元の問題が開発用(dev)なら開発用。判定用(judge)からは判定用だけを作る。

使い方(sudachipy sudachidict_core を入れた Python で):
  python eval/sets/make_bunsetsu.py 元の問題.json [...] --out eval/local/asteria-bunsetsu-dev.json [--each 1000]
"""
import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

from sudachipy import dictionary, tokenizer

KANJI = re.compile("[々〆ヵヶ\u4e00-\u9fff]")
# 前の語に付く語。補助動詞(ている・てくる など)は「非自立可能」で、「て・で」の後だけ付ける。
ATTACHED = ("助詞", "助動詞", "接尾辞")


def hiragana(text):
    return "".join(chr(ord(c) - 0x60) if "\u30a1" <= c <= "\u30f6" else c for c in text)


def bunsetsu(tokens):
    """(表記, 読み) の並び。"""
    out, prev = [], None
    for m in tokens:
        pos, surface = m.part_of_speech(), m.surface()
        mark = pos[0] in ("補助記号", "空白", "記号")
        reading = surface if mark or not m.reading_form() else hiragana(m.reading_form())
        helper = pos[1] == "非自立可能" and pos[0] in ("動詞", "形容詞") and prev and prev[1] in ("て", "で")
        suru = pos[0] == "動詞" and m.dictionary_form() == "する" and prev and prev[0] == "名詞"
        joined = prev and (mark or pos[0] in ATTACHED or helper or suru or prev[0] == "接頭辞")
        if joined and out and not (out[-1][2] and not mark):
            out[-1] = (out[-1][0] + surface, out[-1][1] + reading, mark)
        else:
            out.append((surface, reading, mark))
        prev = (pos[0], surface)
    return [(s, r) for s, r, _ in out]


def same_reading(a, b):
    # 長音と「ー」、助詞の「は・へ・を」の読みの違いはない(reading_form は書いたままのかな)。
    return hiragana(a) == hiragana(b)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("sources", type=Path, nargs="+")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--each", type=int, default=0, help="元の問題 1 つから選ぶ数の上限(ハッシュの順)。0 なら全部")
    args = ap.parse_args()
    d = dictionary.Dictionary()
    tok = d.create()
    items, seen, used, skipped = [], set(), 0, 0
    judge = {"judge" in p.stem or "heldout" in p.stem for p in args.sources}
    if len(judge) != 1 or (judge.pop() != ("judge" in args.out.stem)):
        raise SystemExit("開発用と判定用を混ぜない(出力の名前も合わせる)")
    for path in args.sources:
        rows = []
        for it in json.loads(path.read_text(encoding="utf-8")):
            text = it["expected_output"][0]
            parts = bunsetsu(tok.tokenize(text, tokenizer.Tokenizer.SplitMode.C))
            if not same_reading("".join(r for _, r in parts), it["input"]):
                skipped += 1
                continue
            used += 1
            before = it.get("context_text", "")
            for surface, reading in parts:
                key = (before, reading)
                if KANJI.search(surface) and key not in seen:
                    seen.add(key)
                    rows.append({"index": "", "context_text": before, "input": reading, "expected_output": [surface],
                                 "domain": path.stem.removeprefix("asteria-")})
                before += surface
        if args.each:
            rows.sort(key=lambda r: hashlib.sha256((r["context_text"] + "\t" + r["input"]).encode()).digest())
            rows = rows[: args.each]
        items += rows
    for n, row in enumerate(items, 1):
        row["index"] = f"bs-{n:05d}"
    args.out.write_text(json.dumps(items, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    lengths = sorted(len(r["input"]) for r in items)
    print(f"{args.out}: {len(items)} 問(使った文 {used}、読みが合わず使わなかった文 {skipped}、読みの長さの中央 {lengths[len(lengths) // 2]})",
          file=sys.stderr)


if __name__ == "__main__":
    main()
