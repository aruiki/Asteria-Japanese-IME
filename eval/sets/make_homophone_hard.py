#!/usr/bin/env python3
"""同音語の引っかけ問題(asteria-homophone-hard-{dev,judge}-*.json)を作る(2026-12-22、カード 101)。

元の文は homophone-hard/*.txt(本プロジェクトで作成。AI が書き、読みは辞書 2 種類で照合した)。1 つの読みごとに、
意味の違う語を使う文を並べる。いつも同じ字を選ぶ変換器は、組の一部しか当たらない。

  @はし 箸 橋 端              … 読みと、その読みで問う語
  n {箸}を落とした。          … 型と文。{ } が問う語。{端:はし} で読みを、{足|脚} で許す別の字を書く
  p 前の文 >> {橋}が流された。 … 前の文が手がかり
  d 昨日[行:い]った…          … [ ] は問わない語の読みの指定

型: n 近くに手がかり / d 離れた所に手がかり / r 同じ読みの別の語が 1 文に 2 つ以上 / s 同じ語が 2 回(いつも別の字にすると外れる) / p 前の文が手がかり / k 「、」の向こうに手がかり
@ の行の読みは、問う語の読みの先頭(動詞は語幹)と一致しなければならない。

- 読みは Sudachi と UniDic で一致したものだけを使う。食い違いは一覧に出すので、[ ] で指定して直す。
- 開発用と判定用は、読みのハッシュで組ごとに分ける(同じ読みが両方に出ない)。判定用は調整に使わない。

使い方(sudachipy sudachidict_core fugashi unidic-lite を入れた Python で):
  python eval/sets/make_homophone_hard.py --check      # 読みの食い違いなどを出すだけ
  python eval/sets/make_homophone_hard.py --out eval/sets --date 20261222
"""
import argparse
import collections
import hashlib
import json
import re
import sys
from pathlib import Path

KANJI = re.compile(r"[\u4e00-\u9fff々]")
# 辞書が別の読みを返しやすい語の、ふだんの読み。ほかの読みで使うときは [ ] で書く。
USUAL = {
    "日本": "にほん", "私": "わたし", "明日": "あした", "昨日": "きのう", "今日": "きょう", "昨夜": "ゆうべ", "洗濯物": "せんたくもの",
    "最終日": "さいしゅうび", "外国人": "がいこくじん", "月曜日": "げつようび", "火曜日": "かようび", "水曜日": "すいようび",
    "木曜日": "もくようび", "金曜日": "きんようび", "土曜日": "どようび", "日曜日": "にちようび", "一人": "ひとり", "二人": "ふたり",
    "家": "いえ", "後": "あと", "誕生日": "たんじょうび", "富士山": "ふじさん", "米": "こめ", "山道": "やまみち", "種": "たね", "何分": "なんぷん",
    "村中": "むらじゅう", "一晩中": "ひとばんじゅう", "一気": "いっき", "角": "かど", "側": "がわ", "市場": "いちば", "山小屋": "やまごや",
    "空": "そら", "記念日": "きねんび", "結婚記念日": "けっこんきねんび", "人気": "にんき", "和菓子屋": "わがしや", "博士課程": "はくしかてい",
    "町工場": "まちこうば", "十日": "とおか", "私自身": "わたしじしん",
}
# 文によって読みが変わり、辞書が 2 つとも間違えることがある語。[ ] か { : } で読みを書いた所だけ使う。
AMBIGUOUS = {"方", "何", "社", "十分", "一日", "上手", "辛い", "空い", "二十歳", "生", "表", "主", "他", "行っ", "止め",
             "描い", "描く", "注い", "注ぐ", "脅かす", "汚れ", "避け", "抱い", "潜っ", "臭い", "怒っ", "被っ", "開い", "開く", "開け"}

HERE = Path(__file__).resolve().parent
SOURCE = HERE / "homophone-hard"
MARK = re.compile(r"\{([^{}:|]+)((?:\|[^{}:|]+)*)(?::([^{}]+))?\}|\[([^\[\]:]+):([^\[\]]+)\]")
TYPES = {"n": "近い手がかり", "d": "離れた手がかり", "r": "同じ読みの別の語", "p": "前の文", "k": "読点の向こう",
         "s": "同じ語が 2 回"}


def hira(text):
    return "".join(chr(ord(c) - 0x60) if "\u30a1" <= c <= "\u30f6" else c for c in text)


def is_kana(text):
    return all("\u3041" <= c <= "\u30ff" for c in text)


class Readers:
    def __init__(self):
        from sudachipy import dictionary, tokenizer
        import fugashi
        d = dictionary.Dictionary()
        self.sudachi = d.tokenizer() if hasattr(d, "tokenizer") else d.create()
        self.mode = tokenizer.Tokenizer.SplitMode.C
        self.unidic = fugashi.Tagger()
        self.used = collections.Counter()  # 辞書の読みをそのまま使った語。目で確かめる一覧(--words)。

    def spans(self, text):
        """(始まり, 終わり, 読み) の並びを 2 つの辞書で。"""
        a = [(m.begin(), m.end(), m.reading_form() if KANJI.search(m.surface()) else m.surface())
             for m in self.sudachi.tokenize(text, self.mode)]
        b, at = [], 0
        for w in self.unidic(text):
            start = text.index(w.surface, at)
            at = start + len(w.surface)
            kana = (w.feature.kana or w.surface) if KANJI.search(w.surface) else w.surface
            b.append((start, at, kana))
        return a, b


def reading_with_fixed(spans, text, fixed):
    """fixed(始まり, 終わり, 読み)の所は指定の読みに、残りは辞書の読みにする。語の途中で切れたら None。"""
    out, at = [], 0
    starts = {f[0] for f in fixed}
    bounds = {s for s, _, _ in spans} | {len(text)}
    for start, end, kana in fixed + [(len(text), len(text), "")]:
        if start != at and (start not in bounds or at not in bounds):
            return None
        out += [k for s, e, k in spans if at <= s and e <= start]
        if start < end:
            out.append(kana)
        at = end
        while at not in bounds and at < len(text) and at not in starts:
            # 指定した語の後ろの送りがな(かな)は、そのまま読みになる。
            if not is_kana(text[at]):
                return None
            out.append(text[at])
            at += 1
    return hira("".join(out))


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
        context, _, sentence = body.rpartition(" >> ")
        if (kind == "p") != bool(context):
            raise SystemExit(f"{path.name}:{no}: 型 p と前の文が合わない: {line}")
        yield f"{path.name}:{no}", group, words, kind, context, sentence


def build(readers, group, words, kind, context, sentence):
    """1 問の辞書と、気になる点の一覧。"""
    notes, text, fixed, targets, variants, allowed = [], "", [], [], [""], set()
    at = 0
    for m in MARK.finditer(sentence):
        plain = sentence[at:m.start()]
        text += plain
        variants = [v + plain for v in variants]
        word = m.group(1) or m.group(4)
        kana = m.group(3) or m.group(5)
        start = len(text)
        text += word
        if m.group(1):
            others = [w for w in m.group(2).split("|") if w]
            targets.append((start, start + len(word), word))
            allowed |= {word, *others}
            variants = [v + w for w in [word] + others for v in variants]
        else:
            variants = [v + word for v in variants]
        if kana:
            fixed.append((start, start + len(word), kana))
        at = m.end()
    text += sentence[at:]
    variants = [v + sentence[at:] for v in variants]
    for start, end, _ in readers.spans(text)[0]:
        word = text[start:end]
        if any(f[0] < end and start < f[1] for f in fixed):
            continue
        if word in USUAL:
            fixed.append((start, end, USUAL[word]))
        elif word in AMBIGUOUS:
            notes.append(f"読みを書く語: {word}")
    fixed.sort()
    if not targets:
        return None, ["問う語がない"]
    readings = [reading_with_fixed(s, text, fixed) for s in readers.spans(text)]
    if None in readings:
        notes.append(f"読みの指定が語の途中で切れる: {text}")
    if readings[0] != readings[1]:
        notes.append(f"読みが食い違う: {readings[0]} / {readings[1]}")
    reading = readings[0] or readings[1] or ""
    if KANJI.search(reading):
        notes.append(f"読みに漢字が残る: {reading}")
    for _, _, word in targets:
        if not any(word.startswith(w[0]) for w in words):
            notes.append(f"@ の行にない語: {word}")
    if reading.count(group) < len(targets):
        notes.append(f"問う語の読みが {group} でない: {reading}")
    for start, end, kana in readers.spans(text)[0]:
        if KANJI.search(text[start:end]) and not any(f[0] < end and start < f[1] for f in fixed):
            readers.used[(text[start:end], hira(kana))] += 1
    item = {
        "index": "", "context_text": context, "input": reading, "expected_output": variants,
        "domain": TYPES[kind], "group": group, "target": [w for _, _, w in targets],
        "rival": [w for w in words if w not in allowed],
    }
    return item, notes


def split_of(group):
    """読みのハッシュで分ける。問題を足しても、前からある読みの行き先は変わらない。"""
    return "judge" if hashlib.sha256(("asteria-homophone-hard:" + group).encode()).digest()[0] % 2 else "dev"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--words", type=Path, metavar="確かめた語のファイル",
                    help="辞書の読みをそのまま使った語のうち、ファイルにないものを出す(目で確かめる)")
    ap.add_argument("--out", type=Path)
    ap.add_argument("--date", default="20261222")
    args = ap.parse_args()
    readers = Readers()
    items, bad, seen = [], 0, {}
    for path in sorted(SOURCE.glob("*.txt")):
        for where, group, words, kind, context, sentence in parse(path):
            item, notes = build(readers, group, words, kind, context, sentence)
            key = item and (item["context_text"], item["input"])
            if key in seen:
                notes.append(f"同じ問題がある: {seen[key]}")
            seen[key] = where
            if notes:
                bad += 1
                print(f"{where}: {sentence}\n    " + "\n    ".join(notes))
            else:
                items.append(item)
    counts = collections.Counter(i["group"] for i in items)
    sizes = collections.Counter(split_of(i["group"]) for i in items)
    print(f"使える {len(items)} 問(開発用 {sizes['dev']}・判定用 {sizes['judge']})、{len(counts)} 組。直すもの {bad} 問。型: "
          f"{dict(collections.Counter(i['domain'] for i in items))}", file=sys.stderr)
    if args.words is not None:
        pairs = [f"{w}={k}" for w, k in sorted(readers.used, key=lambda x: x[1])]
        known = set(args.words.read_text(encoding="utf-8").split()) if args.words.is_file() else set()
        print(" ".join(p for p in pairs if p not in known))
    if args.check or args.words is not None:
        return
    if bad:
        raise SystemExit("直すものが残っている(--check で一覧)")
    for name in ("dev", "judge"):
        rows = [i for i in items if split_of(i["group"]) == name]
        for n, row in enumerate(rows, 1):
            row["index"] = f"hh-{name}-{n:04d}"
        path = args.out / f"asteria-homophone-hard-{name}-{args.date}.json"
        path.write_text(json.dumps(rows, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
        print(f"{path}: {len(rows)} 問、{len({r['group'] for r in rows})} 組")


if __name__ == "__main__":
    main()
