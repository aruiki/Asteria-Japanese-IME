#!/usr/bin/env python3
"""普段の文の問題(asteria-everyday-{dev,judge}-*.json)を作る(2026-12-22、カード 101)。

元の文は everyday/*.txt(本プロジェクトで作成。AI が書き、読みは辞書 2 種類で照合した)。@ の行が立場(学生・事務など)、
ほかの行が 1 文。[行:い]った のように書いた所は、その読みを使う。

- 読みは Sudachi と UniDic で一致したものだけを使う。食い違いは一覧に出すので、[ ] で指定して直す。
- 開発用 2/3・判定用 1/3 に、文のハッシュで分ける(文を足しても、前からある文の行き先は変わらない)。判定用は調整に使わない。
- 評価だけに使う。AI の学習には使わない。

使い方(sudachipy sudachidict_core fugashi unidic-lite を入れた Python で):
  python eval/sets/make_everyday.py --check      # 読みの食い違いなどを出すだけ
  python eval/sets/make_everyday.py --out eval/sets --date 20261222
"""
import argparse
import collections
import hashlib
import json
import sys
from pathlib import Path

import make_homophone_hard as base

SOURCE = Path(__file__).resolve().parent / "everyday"


def parse(path):
    who = None
    for no, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("@"):
            who = line[1:].strip()
            continue
        if who is None:
            raise SystemExit(f"{path.name}:{no}: 立場(@)がない: {line}")
        yield f"{path.name}:{no}", who, line


def reading_of(readers, sentence):
    """(文, 読み, 気になる点)。"""
    text, fixed, notes, at = "", [], [], 0
    for m in base.MARK.finditer(sentence):
        if not m.group(4):
            raise SystemExit(f"この問題では {{ }} を使わない: {sentence}")
        text += sentence[at:m.start()]
        fixed.append((len(text), len(text) + len(m.group(4)), m.group(5)))
        text += m.group(4)
        at = m.end()
    text += sentence[at:]
    spans = readers.spans(text)
    for start, end, _ in spans[0]:
        word = text[start:end]
        if any(f[0] < end and start < f[1] for f in fixed):
            continue
        if word in base.USUAL:
            fixed.append((start, end, base.USUAL[word]))
        elif word in base.AMBIGUOUS:
            notes.append(f"読みを書く語: {word}")
    fixed.sort()
    readings = [base.reading_with_fixed(s, text, fixed) for s in spans]
    if None in readings:
        notes.append(f"読みの指定が語の途中で切れる: {text}")
    if readings[0] != readings[1]:
        notes.append(f"読みが食い違う: {readings[0]} / {readings[1]}")
    reading = readings[0] or readings[1] or ""
    if base.KANJI.search(reading):
        notes.append(f"読みに漢字が残る: {reading}")
    return text, reading, notes


def split_of(text):
    return "judge" if hashlib.sha256(("asteria-everyday:" + text).encode()).digest()[0] % 3 == 0 else "dev"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--out", type=Path)
    ap.add_argument("--date", default="20261222")
    args = ap.parse_args()
    if not args.check and args.out is None:
        ap.error("--check か --out を付ける")
    readers = base.Readers()
    items, bad, seen = [], 0, {}
    for path in sorted(SOURCE.glob("*.txt")):
        for where, who, sentence in parse(path):
            text, reading, notes = reading_of(readers, sentence)
            if reading in seen:
                notes.append(f"同じ問題がある: {seen[reading]}")
            seen[reading] = where
            if notes:
                bad += 1
                print(f"{where}: {sentence}\n    " + "\n    ".join(notes))
                continue
            items.append({"index": "", "context_text": "", "input": reading, "expected_output": [text], "domain": who})
    rows = {name: [i for i in items if split_of(i["expected_output"][0]) == name] for name in ("dev", "judge")}
    print(f"使える {len(items)} 文(開発用 {len(rows['dev'])}・判定用 {len(rows['judge'])})。直すもの {bad} 文。立場: "
          f"{dict(collections.Counter(i['domain'] for i in items))}", file=sys.stderr)
    if args.check:
        return
    if bad:
        raise SystemExit("直すものが残っている(--check で一覧)")
    for name, part in rows.items():
        for n, row in enumerate(part, 1):
            row["index"] = f"ev-{name}-{n:04d}"
        path = args.out / f"asteria-everyday-{name}-{args.date}.json"
        path.write_text(json.dumps(part, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
        print(f"{path}: {len(part)} 文")


if __name__ == "__main__":
    main()
