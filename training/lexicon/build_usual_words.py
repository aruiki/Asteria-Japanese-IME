"""言葉を 1 つだけ打ったときに、ふだん書くほうを先に出すための表(crates/asteria-engine/src/alone.tsv)を作る。

前の文がないと、AI は「たいしょう」を「大正」に、「しんぞう」を「新造」にすることがある。人が書いた文で、同じ読みの言葉が
どれだけ使われているかを数え、5 倍以上の差があるものだけを、めったに書かないほうから直す。

数え方: 漢字 2〜4 字の言葉のうち、後ろが助詞・記号・文の終わりのもの。「目指す」の「目指」、「約 3 年間」の「年間」は数えない。
言葉は、主な読み 1 つにだけ数える(「生地」は「きじ」で、「せいち」ではない)。表に入れるのは言葉だけで、文は入れない。

使い方: python -X utf8 training/lexicon/build_usual_words.py --dict data/dict-src/mozc --text <1 行 1 文のファイル>
決め方は docs/adr/0147、数字は docs/verification/one-word-20270102.md。
"""
import argparse
import collections
import re
from pathlib import Path

WORD = re.compile(r"(?<![0-9０-９A-Za-zァ-ヶー一-龥々])([一-龥々]{2,4})(?![一-龥々ァ-ヶー0-9A-Za-z])(.?)")
PARTICLES = set("はがをにのもでとやかへだなよねっ")
NOUNS = {"一般", "サ変接続", "形容動詞語幹", "副詞可能", "ナイ形容詞語幹"}
MIN_COUNT = 15
RATIO = 5
MIN_READING = 3
# 材料の文では片方に偏るが、仕事や学校ではもう片方もよく使う読み。表に入れない(備品、進級、換算、超過、政令、法政、治験)。
BOTH_USUAL = {"びひん", "しんきゅう", "かんさん", "ちょうか", "せいれい", "ほうせい", "ちけん"}

# 手紙の書き出し。材料の文にはほとんど出ないが、1 つだけ打つなら、これを書く。
LETTERS = {"はいふく": ("拝復", "佩服 早福 灰福"), "きんけい": ("謹啓", "近景 金京 金渓 金鶏 錦鶏")}


def read_dictionary(folder):
    ids = {}
    for line in open(folder / "id.def", encoding="utf-8"):
        number, _, name = line.strip().partition(" ")
        ids[int(number)] = name.split(",")
    words = collections.defaultdict(dict)  # 言葉 → 読み → (コスト, 名詞か)
    for path in sorted(folder.glob("dictionary0*.txt")):
        for line in open(path, encoding="utf-8"):
            reading, left, _, cost, word = line.rstrip("\n").split("\t")[:5]
            if re.fullmatch("[一-龥々]{2,4}", word):
                part = ids[int(left)]
                row = (int(cost), not (part[0] == "名詞" and part[1] in NOUNS))
                words[word][reading] = min(row, words[word].get(reading, (99999, True)))
    return words


def count(path):
    seen = collections.Counter()
    for line in open(path, encoding="utf-8"):
        for m in WORD.finditer(line):
            if m[2] in PARTICLES or not "ぁ" <= m[2] <= "ん":
                seen[m[1]] += 1
    return seen


def build(words, seen):
    usual, same = collections.defaultdict(list), collections.defaultdict(set)
    for word, readings in words.items():
        for reading in readings:
            same[reading].add(word)
        (_, not_noun), reading = min((row, reading) for reading, row in readings.items())
        if not not_noun and len(reading) >= MIN_READING:
            usual[reading].append(word)
    for reading in sorted((usual.keys() | LETTERS.keys()) - BOTH_USUAL):
        if reading in LETTERS:
            yield "\t".join([reading, *LETTERS[reading]])
            continue
        times, best = max((seen[w], w) for w in usual[reading])
        rare = sorted(w for w in same[reading] if w != best and times >= RATIO * (seen[w] + 1))
        if times >= MIN_COUNT and rare:
            yield "\t".join([reading, best, " ".join(rare)])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dict", type=Path, required=True)
    ap.add_argument("--text", type=Path, required=True)
    ap.add_argument("--out", type=Path,
                    default=Path(__file__).parents[2] / "crates/asteria-engine/src/alone.tsv")
    args = ap.parse_args()
    rows = list(build(read_dictionary(args.dict), count(args.text)))
    head = "# 読み\tふだん書く言葉\tめったに書かない言葉。training/lexicon/build_usual_words.py が作る。手で直さない。\n"
    args.out.write_text(head + "\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    print(len(rows), "読み")


if __name__ == "__main__":
    main()
