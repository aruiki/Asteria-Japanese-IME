#!/usr/bin/env python3
"""Mozc の単漢字の一覧にない字(JIS 第 3 水準、Windows の拡張漢字、名簿で使う異体字)の一覧を作る(#388)。

- 読みと異体字の関係は Unicode の Unihan データベース(Unicode License v3)から取る。版と SHA-256 を固定する。
- 作るもの: <Mozc>/src/data/single_kanji/single_kanji_extra.tsv(読み<TAB>字の並び)と、
  variant_rule.txt の「異体字」の節に足す行(候補の説明「吉の異体字」)。辞書はコミットしないので、
  パッチを当てた後に毎回これで作る(CI も手元も。ないと Mozc のビルドが止まる)。
- 元の single_kanji.tsv は変えない。足した字は、同じ読みの一覧の後ろに並ぶ。
- 読みは、元の一覧にある読みだけを使う(「あらわれる」のような活用の読みは、元の一覧と同じく入れない)。
  1 つも残らない字は、短い読みを 1 つだけ使う。

使い方: python -X utf8 mozc/tools/gen_single_kanji_extra.py --mozc-src <Mozc>/src [--unihan <取得済みの Unihan.zip>]
"""
import argparse
import collections
import hashlib
import io
import re
import sys
import unicodedata
import zipfile
from pathlib import Path

from retry_open import retry_open

URL = "https://www.unicode.org/Public/17.0.0/ucd/Unihan.zip"
SHA256 = "f7a48b2b545acfaa77b2d607ae28747404ce02baefee16396c5d2d7a8ef34b5e"
# 規格の一覧の外で、名字などに使う字。
NAMES = "𠮷槗𡈽𣘺𠀋"
# Unihan に関係が載っていない、名簿でよく使う異体字(字 → もとの字)。
BASES = {"𠮷": "吉", "桒": "桑", "圡": "土", "𡈽": "土", "㐂": "喜", "槗": "橋", "𣘺": "橋", "𠀋": "丈", "﨔": "欅",
         "靍": "鶴", "靎": "鶴", "靏": "鶴", "栁": "柳", "濵": "浜", "﨏": "迫"}
READINGS = {"槗": ["きょう", "はし"], "𣘺": ["きょう", "はし"], "𡈽": ["ど", "と", "つち"], "𠀋": ["じょう", "たけ"],
            "𠮷": ["きち", "きつ", "よし"], "圡": ["ど", "と", "つち"], "﨏": ["さこ"]}
MARK_BEGIN = "# Asteria: ここから下は mozc/tools/gen_single_kanji_extra.py が作る(#388)。"
VARIANT_FIELDS = ("kZVariant", "kSemanticVariant", "kTraditionalVariant", "kSimplifiedVariant")


def hiragana(s):
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in s)


def in_jis_level12(c):
    try:
        return len(c.encode("euc_jp")) == 2
    except UnicodeEncodeError:
        return False


def is_kanji(c):
    o = ord(c)
    return 0x3400 <= o <= 0x9FFF or 0xF900 <= o <= 0xFAFF or o >= 0x20000


def targets():
    """JIS 第 3 水準の漢字、Windows(cp932)の拡張漢字、名字などに使う字。"""
    out = set(NAMES)
    for hi in range(0xA1, 0xFF):
        for lo in range(0xA1, 0xFF):
            try:
                out.add(bytes([hi, lo]).decode("euc_jis_2004"))
            except UnicodeDecodeError:
                pass
    for hi in (*range(0xED, 0xEF), *range(0xFA, 0xFD)):
        for lo in range(0x40, 0xFD):
            try:
                out.add(bytes([hi, lo]).decode("cp932"))
            except UnicodeDecodeError:
                pass
    return {c for c in out if len(c) == 1 and is_kanji(c) and not in_jis_level12(c)}


def read_unihan(data):
    fields = collections.defaultdict(dict)
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for name in ("Unihan_Readings.txt", "Unihan_Variants.txt"):
            for line in io.TextIOWrapper(z.open(name), encoding="utf-8"):
                if line.startswith("U+"):
                    code, key, value = line.rstrip("\n").split("\t")
                    fields[key][chr(int(code[2:], 16))] = value
    return fields


def old_kana(r):
    """古い仮名遣いの読みか(くわう、せふ など)。"""
    return bool(re.search(r"[ゐゑを]|[くぐ]わ.|.ふ$|[^ぁ-んー]", r))


def readings(c, unihan, known):
    if c in READINGS:
        return READINGS[c]
    value = unihan["kJapanese"].get(c) or unihan["kJapanese"].get(unicodedata.normalize("NFKC", c), "")
    all_ = list(dict.fromkeys(hiragana(r) for r in value.split()))
    all_ = [r for r in all_ if not old_kana(r)]
    use = [r for r in all_ if r in known]
    return use or sorted(all_, key=len)[:1]


def base_of(c, unihan):
    """もとの字(JIS 第 1・第 2 水準で、同じ読みがあるもの)。1 つに決まらないときは None。"""
    if c in BASES:
        return BASES[c]
    compat = unicodedata.normalize("NFKC", c)
    if compat != c and in_jis_level12(compat):
        return compat
    mine = set(unihan["kJapanese"].get(c, "").split())
    found = []
    for field in VARIANT_FIELDS:
        for token in unihan[field].get(c, "").split():
            b = chr(int(token.split("<")[0][2:], 16))
            if b != c and b not in found and in_jis_level12(b) and mine & set(unihan["kJapanese"].get(b, "").split()):
                found.append(b)
    return found[0] if len(found) == 1 else None


def build(single_kanji_lines, variant_text, unihan):
    known, have = {}, set()
    for line in single_kanji_lines:
        if line and not line.startswith("#"):
            reading, chars = line.split("\t")[:2]
            known[reading] = chars
            have |= set(chars)
    rows, variants, unread = collections.defaultdict(list), [], []
    described = {line.split("\t")[0] for line in variant_text.split("\n") if "\t" in line and not line.startswith("#")}
    for c in sorted(targets() - have):
        rs = readings(c, unihan, known)
        if not rs:
            unread.append(c)
            continue
        for r in rs:
            rows[r].append(c)
        b = base_of(c, unihan)
        if b and c not in described:
            variants.append(f"{c}\t{b}")
    # もとの字が分かるもの(名簿で使う異体字など)を先に並べる。
    known_base = {v.split("\t")[0] for v in variants} | described
    text = "".join(f"{r}\t{''.join(sorted(cs, key=lambda c: (c not in BASES, c not in known_base, c)))}\n"
                   for r, cs in sorted(rows.items()))
    return text, variants, unread


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--mozc-src", type=Path, required=True)
    ap.add_argument("--unihan", type=Path)
    args = ap.parse_args()
    data = args.unihan.read_bytes() if args.unihan else retry_open(URL, timeout=120).read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        sys.exit("Unihan.zip の SHA-256 が合わない")
    folder = args.mozc_src / "data/single_kanji"
    rule = folder / "variant_rule.txt"
    variant_text = rule.read_text(encoding="utf-8").split(MARK_BEGIN)[0].rstrip("\n") + "\n"
    lines = (folder / "single_kanji.tsv").read_text(encoding="utf-8").splitlines()
    text, variants, unread = build(lines, variant_text, read_unihan(data))
    head = ("# Asteria: Mozc の単漢字の一覧(single_kanji.tsv)にない字。mozc/tools/gen_single_kanji_extra.py が作る(#388)。\n"
            "# 読みは Unicode の Unihan データベースから(Unicode License v3)。\n")
    (folder / "single_kanji_extra.tsv").write_text(head + text, encoding="utf-8", newline="\n")
    rule.write_text(f"{variant_text}\n{MARK_BEGIN}\n異体字\n" + "\n".join(variants) + "\n", encoding="utf-8", newline="\n")
    chars = {c for line in text.splitlines() for c in line.split("\t")[1]}
    print(f"足した字 {len(chars)}、読み {len(text.splitlines())}、異体字の説明 {len(variants)}、読みが分からず入れない字 {len(unread)}: {''.join(unread)}")


if __name__ == "__main__":
    main()
