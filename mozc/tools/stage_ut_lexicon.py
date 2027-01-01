"""公開辞書 mozcdic-ut-jawiki(日本語版 Wikipedia から作られた Mozc 向けの追加辞書)から、新しい固有名詞の辞書
name_lexicon.tsv を作って置く(カード 99、docs/verification/new-words-ut-20261208.md)。

- 取得元はコミットで固定し、SHA-256 を確かめる。合わなければ止まる。辞書本文はリポジトリに入れない。
- Mozc の辞書(dictionary_oss)と短文の語彙(short_lexicon.tsv)にすでにある(読み, 表記)は入れない。
- 品詞は固有名詞・一般(1920)。コストは Mozc の辞書の同じ品詞のコストの中央値 + COST_OFFSET(事前に固定)。
  珍しい語として低い順位で入れ、普段の変換を邪魔しない。
- 出力は Mozc の辞書(--define=asteria_name_lexicon=true)と、AI のエンジンの辞書(asteria-dictc)の両方が読む形式
  「読み<TAB>左ID<TAB>右ID<TAB>コスト<TAB>表記」。
- 公開辞書に正しい読みで入っていない語は、手で足す一覧 <Mozc>/src/data/kotori/name_additions.tsv(パッチで入る)
  から加える(#295)。品詞とコストは公開辞書の語と同じ。Mozc の辞書にすでにある組は入れない。
  AI もこの一覧を読み、この語を別の語に変えない(rewriter/lm_rewriter.cc)。
- どの辞書にもない一般の語は mozc/tools/word_additions.tsv から加える。品詞は名詞・一般で、AI はこの語を特別扱いしない。
  数え方(二羽・二膳。3 列目が「数え方」)は、品詞を Mozc の「二話」と同じ 数 + 助数詞 に、コストを同じ組の語の中央値にする(#504)。

使い方: python -X utf8 mozc/tools/stage_ut_lexicon.py --mozc-src <Mozc>/src --out <出力先>... [--cache <取得済みの .bz2>]
短文の語彙を先に <Mozc>/src/data/kotori/short_lexicon.tsv へ置いておく。
"""
import argparse
import bz2
import hashlib
import statistics
import sys
from pathlib import Path

from retry_open import retry_open

COMMIT = "cd3c637e2e41042da3d66e6268891d619eb8951f"  # 2026-11-03
URL = f"https://raw.githubusercontent.com/utuhiro78/mozcdic-ut-jawiki/{COMMIT}/mozcdic-ut-jawiki.txt.bz2"
SHA256 = "0a90916bd50f9945eeb2eef9878ff3b49801e1fcbcc57360fef99cdbbe5a9a59"
POS_ID = 1920  # 名詞,固有名詞,一般
WORD_ID = 1851  # 名詞,一般
COUNTER_IDS = (2046, 2011)  # 名詞,数,漢数字 + 名詞,接尾,助数詞
COUNTER = "数え方"
WORD_ADDITIONS = Path(__file__).with_name("word_additions.tsv")
COST_OFFSET = 1000
MAX_READING = 40
# 名字の異体字(#388)。Mozc の辞書には「髙橋」はあるが、「𠮷田」のように抜けているものが多い。よくある名字の字を替えた語を足す。
# 元の名字より後ろに出るよう、コストを足す(Mozc の辞書の「高橋」と「髙橋」の差は 929、「浜田」と「濵田」は 1219)。
SURNAME_ID = 1923  # 名詞,固有名詞,人名,姓
SURNAME_MAX_COST = 5500
SURNAME_VARIANT_OFFSET = 1200
PLACE_IDS = (1924, 1925, 1929)  # 地域。地名として使う方がずっと多い語(横浜・船橋)は、字を替えない
PLACE_MARGIN = 330
NOT_SURNAMES = {"吉田羊"}  # 名字として入っている、人の名前の全体
SURNAME_VARIANTS = {"吉": "𠮷", "高": "髙", "崎": "﨑", "柳": "栁", "浜": "濵", "桑": "桒", "土": "圡", "橋": "槗", "喜": "㐂",
                    "瀬": "瀨", "徳": "德", "黒": "黑", "増": "增", "鶴": "靏"}


def read_additions(lines):
    """手で足す一覧(読み<TAB>表記<TAB>出どころ)を、mozcdic-ut と同じ形の行にする。# で始まる行と空行は飛ばす。"""
    out = []
    for n, line in enumerate(lines, 1):
        if not line.strip() or line.startswith("#"):
            continue
        p = line.split("\t")
        if len(p) < 2 or not p[0] or not p[1]:
            raise ValueError(f"name_additions.tsv の {n} 行目の形が違う: {line!r}")
        counter = len(p) > 2 and p[2].strip() == COUNTER
        out.append(f"{p[0]}\t0000\t0000\t0\t{p[1]}" + (f"\t{COUNTER}" if counter else ""))
    return out


def surname_variants(mozc_lines):
    """よくある名字の、字を 1 つだけ異体字に替えた語(読み, コスト, 表記)。"""
    names, places = {}, {}
    for line in mozc_lines:
        r, lid, _rid, cost, s = line.split("\t")[:5]
        if not 2 <= len(s) <= 3 or s in NOT_SURNAMES:
            continue
        if int(lid) == SURNAME_ID and int(cost) <= SURNAME_MAX_COST:
            names[r, s] = min(names.get((r, s), 99999), int(cost))
        elif int(lid) in PLACE_IDS:
            places[r, s] = min(places.get((r, s), 99999), int(cost))
    out = {}
    for (r, s), cost in names.items():
        if places.get((r, s), 99999) < cost - PLACE_MARGIN:
            continue
        for base, variant in SURNAME_VARIANTS.items():
            if s.count(base) == 1:
                out[r, s.replace(base, variant)] = cost + SURNAME_VARIANT_OFFSET
    return [(r, cost, s) for (r, s), cost in out.items()]


def build(ut_lines, mozc_lines, short_lines, additions=(), words=()):
    """mozcdic-ut の行から、Mozc にない組だけを TSV の行にする(順序は入力のまま、重複は先を残す)。
    手で足す固有名詞(additions)と一般の語(words)は最後に加える。"""
    known, costs, counter_costs = set(), [], []
    for line in mozc_lines:
        r, lid, rid, cost, s = line.split("\t")[:5]
        known.add((r, s))
        if int(lid) == POS_ID:
            costs.append(int(cost))
        elif (int(lid), int(rid)) == COUNTER_IDS:
            counter_costs.append(int(cost))
    for line in short_lines:
        p = line.split("\t")
        if len(p) >= 5:
            known.add((p[0], p[4]))
    cost = int(statistics.median(costs)) + COST_OFFSET
    out, seen = [], set()
    for pos, line in [(POS_ID, x) for x in (*ut_lines, *additions)] + [(WORD_ID, x) for x in words]:
        p = line.split("\t")
        if len(p) < 5:
            continue
        r, s = p[0], p[4]
        if not r or not s or len(r) > MAX_READING or (r, s) in known or (r, s) in seen:
            continue
        if any(c in r + s for c in "\t\r\n\0"):
            continue
        seen.add((r, s))
        if p[-1] == COUNTER:
            left, right = COUNTER_IDS
            out.append(f"{r}\t{left}\t{right}\t{int(statistics.median(counter_costs))}\t{s}")
        else:
            out.append(f"{r}\t{pos}\t{pos}\t{cost}\t{s}")
    for r, c, s in surname_variants(mozc_lines):
        if (r, s) not in known and (r, s) not in seen:
            seen.add((r, s))
            out.append(f"{r}\t{SURNAME_ID}\t{SURNAME_ID}\t{c}\t{s}")
    return out, cost


def fetch(cache):
    data = Path(cache).read_bytes() if cache else retry_open(URL, timeout=120).read()
    actual = hashlib.sha256(data).hexdigest()
    if actual != SHA256:
        sys.exit(f"mozcdic-ut-jawiki の SHA-256 が合わない(期待 {SHA256}、実際 {actual})")
    return bz2.decompress(data).decode("utf-8").splitlines()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--mozc-src", type=Path, required=True)
    ap.add_argument("--out", type=Path, action="append", required=True)
    ap.add_argument("--cache", default="")
    args = ap.parse_args()
    short = args.mozc_src / "data/kotori/short_lexicon.tsv"
    if not short.is_file():
        sys.exit(f"{short} がない(短文の語彙を先に置く)")
    mozc_lines = []
    for f in sorted((args.mozc_src / "data/dictionary_oss").glob("dictionary0*.txt")):
        mozc_lines += f.read_text(encoding="utf-8").splitlines()
    additions_file = args.mozc_src / "data/kotori/name_additions.tsv"
    if not additions_file.is_file():
        sys.exit(f"{additions_file} がない(パッチを当てた Mozc を指す)")
    additions = read_additions(additions_file.read_text(encoding="utf-8").splitlines())
    words = read_additions(WORD_ADDITIONS.read_text(encoding="utf-8").splitlines())
    rows, cost = build(fetch(args.cache), mozc_lines, short.read_text(encoding="utf-8").splitlines(),
                       additions, words)
    text = "\n".join(rows) + "\n"
    for out in args.out:
        out.mkdir(parents=True, exist_ok=True)
        (out / "name_lexicon.tsv").write_text(text, encoding="utf-8", newline="\n")
    digest = hashlib.sha256(text.encode("utf-8")).hexdigest()
    print(f"name_lexicon.tsv {len(rows)} 語(手で足す固有名詞 {len(additions)}・一般の語 {len(words)})、コスト {cost}、SHA-256 {digest}")


if __name__ == "__main__":
    main()
