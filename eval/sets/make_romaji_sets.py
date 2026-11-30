"""かなの評価セットから、ローマ字で打ったキーの評価セットを作る(ADR 0093 の段 2b)。

かなの評価では、打ったキーの情報(打ち間違い、英単語、ローマ字の書き方の揺れ)が見えない。製品はキーを受け取るので、
キーを観測として扱う設計(段 2c)を測るために、同じ問題をキーの並びにする。

作るもの(どれも `romaji` に打ったキー、`input` に意図した読み、`expected_output` は元のまま):
  - clean: 打ち間違いなし。書き方はヘボン式(shi・tsu・chi・fu・ja)と訓令式(si・tu・ti・hu・zya)を問題ごとに混ぜる。
    `asteria-ime-eval` の `reading_differs` が 0 であること(ローマ字の作り方の確かめ)。
  - typo: 1 問に 1 か所だけ打ち間違える。打ち間違いの作り方は**変換器と無関係**(QWERTY のキーの位置だけで決める):
    隣のキーへの置き換え・抜け・隣のキーの挿入・前後の入れ替え。種類の重みは仮の値(下の TYPO_WEIGHTS)。
    変換器の確率や辞書は使わない(使うと、変換器が得意な間違いだけが並ぶ)。打った読みが意図した読みと同じになる
    間違い(例: n を 1 つ足しても「ん」のまま)は選び直す。

調整用(dev)と判定用(judge)を分ける:
  - dev: asteria-daily・asteria-short-dev-20261022・asteria-homophone(もともと調整に使っているセット)
  - judge: asteria-heldout・asteria-short-heldout-20261022(**調整に使わない**)
英単語を含む入力(段 2b の (c))は、既存の asteria-romaji-english-20261028.json(と -conflicts-)を使う。

使い方: python eval/sets/make_romaji_sets.py [--seed 20261130]
"""
import argparse
import json
import random
from pathlib import Path

HERE = Path(__file__).resolve().parent
DATE = "20261130"
SOURCES = {
    "dev": ["asteria-daily", "asteria-short-dev-20261022", "asteria-homophone"],
    "judge": ["asteria-heldout", "asteria-short-heldout-20261022"],
}

# 1 文字のかな。訓令式とヘボン式で違うものは (訓令, ヘボン)。
BASE = {
    "あ": "a", "い": "i", "う": "u", "え": "e", "お": "o",
    "か": "ka", "き": "ki", "く": "ku", "け": "ke", "こ": "ko",
    "が": "ga", "ぎ": "gi", "ぐ": "gu", "げ": "ge", "ご": "go",
    "さ": "sa", "し": ("si", "shi"), "す": "su", "せ": "se", "そ": "so",
    "ざ": "za", "じ": ("zi", "ji"), "ず": "zu", "ぜ": "ze", "ぞ": "zo",
    "た": "ta", "ち": ("ti", "chi"), "つ": ("tu", "tsu"), "て": "te", "と": "to",
    "だ": "da", "ぢ": "di", "づ": "du", "で": "de", "ど": "do",
    "な": "na", "に": "ni", "ぬ": "nu", "ね": "ne", "の": "no",
    "は": "ha", "ひ": "hi", "ふ": ("hu", "fu"), "へ": "he", "ほ": "ho",
    "ば": "ba", "び": "bi", "ぶ": "bu", "べ": "be", "ぼ": "bo",
    "ぱ": "pa", "ぴ": "pi", "ぷ": "pu", "ぺ": "pe", "ぽ": "po",
    "ま": "ma", "み": "mi", "む": "mu", "め": "me", "も": "mo",
    "や": "ya", "ゆ": "yu", "よ": "yo",
    "ら": "ra", "り": "ri", "る": "ru", "れ": "re", "ろ": "ro",
    "わ": "wa", "を": "wo", "ん": "nn", "ゔ": "vu",
    "ぁ": "la", "ぃ": "li", "ぅ": "lu", "ぇ": "le", "ぉ": "lo",
    "ゃ": "lya", "ゅ": "lyu", "ょ": "lyo", "ゎ": "lwa", "っ": "ltu",
    "ー": "-", "、": ",", "。": ".", "？": "?", "！": "!",
}
# 2 文字のかな(拗音など)。
PAIRS = {
    "きゃ": "kya", "きゅ": "kyu", "きょ": "kyo", "ぎゃ": "gya", "ぎゅ": "gyu", "ぎょ": "gyo",
    "しゃ": ("sya", "sha"), "しゅ": ("syu", "shu"), "しょ": ("syo", "sho"), "しぇ": "she",
    "じゃ": ("zya", "ja"), "じゅ": ("zyu", "ju"), "じょ": ("zyo", "jo"), "じぇ": "je",
    "ちゃ": ("tya", "cha"), "ちゅ": ("tyu", "chu"), "ちょ": ("tyo", "cho"), "ちぇ": "che",
    "ぢゃ": "dya", "ぢゅ": "dyu", "ぢょ": "dyo",
    "にゃ": "nya", "にゅ": "nyu", "にょ": "nyo", "ひゃ": "hya", "ひゅ": "hyu", "ひょ": "hyo",
    "びゃ": "bya", "びゅ": "byu", "びょ": "byo", "ぴゃ": "pya", "ぴゅ": "pyu", "ぴょ": "pyo",
    "みゃ": "mya", "みゅ": "myu", "みょ": "myo", "りゃ": "rya", "りゅ": "ryu", "りょ": "ryo",
    "ふぁ": "fa", "ふぃ": "fi", "ふぇ": "fe", "ふぉ": "fo", "ふゅ": "fyu",
    "てぃ": "thi", "でぃ": "dhi", "でゅ": "dhu", "とぅ": "twu", "どぅ": "dwu",
    "うぃ": "wi", "うぇ": "we", "うぉ": "uxo", "ゔぁ": "va", "ゔぃ": "vi", "ゔぇ": "ve", "ゔぉ": "vo",
    "つぁ": "tsa", "つぃ": "tsi", "つぇ": "tse", "つぉ": "tso",
}
VOWELS = set("aiueo")

# QWERTY の隣のキー(同じ段の左右と、上下の段の近いキー)。
ROWS = ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
OFFSET = [0.0, 0.25, 0.75]


def _neighbors():
    pos = {c: (r, i + OFFSET[r]) for r, row in enumerate(ROWS) for i, c in enumerate(row)}
    return {c: sorted(d for d, (r2, x2) in pos.items()
                      if d != c and abs(r2 - r) <= 1 and abs(x2 - x) <= 1.0)
            for c, (r, x) in pos.items()}


NEIGHBORS = _neighbors()
# 打ち間違いの種類の重み(仮の値。変換の結果を見て決めていない)。
TYPO_WEIGHTS = {"substitute": 0.4, "omit": 0.3, "insert": 0.15, "transpose": 0.15}


def pick(v, hepburn):
    return v if isinstance(v, str) else v[1 if hepburn else 0]


def kana_units(kana):
    """かなを打鍵の単位(1〜2 文字)に分ける。"""
    units, i = [], 0
    while i < len(kana):
        if kana[i:i + 2] in PAIRS:
            units.append(kana[i:i + 2])
            i += 2
        else:
            units.append(kana[i])
            i += 1
    return units


def to_romaji(kana, hepburn):
    """かなをローマ字のキーにする。表にない文字があれば None。"""
    units = kana_units(kana)
    if any(u not in PAIRS and u not in BASE for u in units):
        return None
    keys = [pick(PAIRS[u] if u in PAIRS else BASE[u], hepburn) for u in units]
    text = ""
    for i, (u, k) in enumerate(zip(units, keys)):
        rest = "".join(keys[i + 1:])
        consonant = bool(rest) and rest[0].isalpha() and rest[0] not in VOWELS
        if u == "ん":
            # 次が子音(n・y を除く)なら n 1 つ。母音・n・y・記号・終わりの前は nn。
            k = "n" if consonant and rest[0] not in "ny" else "nn"
        elif u == "っ" and consonant and rest[0] != "n":
            k = rest[0]  # 次の子音を重ねる(ch は c を重ねる)
        text += k
    return text


def typo(romaji, rnd, reading_of):
    """1 か所だけ打ち間違えたキーの並び。読みが変わらない間違いは選び直す。"""
    target = reading_of(romaji)
    letters = [i for i, c in enumerate(romaji) if c in NEIGHBORS]
    for _ in range(200):
        kind = rnd.choices(list(TYPO_WEIGHTS), weights=list(TYPO_WEIGHTS.values()))[0]
        i = rnd.choice(letters)
        c = romaji[i]
        if kind == "substitute":
            out = romaji[:i] + rnd.choice(NEIGHBORS[c]) + romaji[i + 1:]
        elif kind == "omit":
            out = romaji[:i] + romaji[i + 1:]
        elif kind == "insert":
            out = romaji[:i + 1] + rnd.choice(NEIGHBORS[c]) + romaji[i + 1:]
        else:
            if i + 1 >= len(romaji) or romaji[i + 1] == c:
                continue
            out = romaji[:i] + romaji[i + 1] + c + romaji[i + 2:]
        if out and reading_of(out) != target:
            return out, kind
    raise RuntimeError(f"打ち間違いを作れない: {romaji}")


def _romaji_to_kana_table():
    table = {"yi": "い", "wu": "う", "ye": "いぇ", "xtu": "っ", "ltsu": "っ", "xtsu": "っ", "nn": "ん", "n'": "ん",
             "tyi": "ちぃ", "cya": "ちゃ", "cyu": "ちゅ", "cyo": "ちょ", "jya": "じゃ", "jyu": "じゅ", "jyo": "じょ"}
    for d in (BASE, PAIRS):
        for kana, v in d.items():
            for r in ((v,) if isinstance(v, str) else v):
                table.setdefault(r, kana)
    for small, kana in (("x", None), ("l", None)):
        for v in "aiueo":
            table.setdefault(small + v, BASE_SMALL[v])
    return table


BASE_SMALL = {"a": "ぁ", "i": "ぃ", "u": "ぅ", "e": "ぇ", "o": "ぉ"}
ROMAJI_TO_KANA = _romaji_to_kana_table()
LONGEST = max(map(len, ROMAJI_TO_KANA))


def kana_of(romaji):
    """ローマ字のキーを MS-IME の表に近い規則でかなにする(打ち間違いが読みを変えたかの判定だけに使う)。
    本当の読みは asteria-ime-eval の Composer で作り、`reading_differs` で確かめる。"""
    out, i = "", 0
    while i < len(romaji):
        c = romaji[i]
        nxt = romaji[i + 1] if i + 1 < len(romaji) else ""
        if c == nxt and c.isalpha() and c not in VOWELS and c != "n":
            out, i = out + "っ", i + 1
            continue
        if c == "n" and (not nxt or (nxt not in VOWELS and nxt not in "ny'")):  # 終わりの n 1 つも確定で「ん」
            out, i = out + "ん", i + 1
            continue
        for n in range(min(LONGEST, len(romaji) - i), 0, -1):
            if romaji[i:i + n] in ROMAJI_TO_KANA:
                out, i = out + ROMAJI_TO_KANA[romaji[i:i + n]], i + n
                break
        else:
            out, i = out + c, i + 1
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--seed", type=int, default=20261130)
    args = ap.parse_args()
    for split, names in SOURCES.items():
        rnd = random.Random(f"{args.seed}-{split}")
        clean, typos, skipped = [], [], []
        for name in names:
            for it in json.loads((HERE / f"{name}.json").read_text(encoding="utf-8")):
                hepburn = rnd.random() < 0.5
                r = to_romaji(it["input"], hepburn)
                if r is None:
                    skipped.append(f"{name}/{it['index']}")
                    continue
                base = {"index": f"{name}/{it['index']}", "context_text": it.get("context_text", ""),
                        "input": it["input"], "romaji": r, "expected_output": it["expected_output"]}
                clean.append(base)
                assert kana_of(r) == it["input"], (r, kana_of(r))
                t, kind = typo(r, rnd, kana_of)
                typos.append(dict(base, romaji=t, typo=kind))
        for kind, items in (("clean", clean), ("typo", typos)):
            out = HERE / f"asteria-romaji-{kind}-{split}-{DATE}.json"
            out.write_text(json.dumps(items, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
            print(f"{out.name}: {len(items)} 問")
        if skipped:
            print(f"{split}: 表にない文字で外した {len(skipped)} 問: {', '.join(skipped)}")


if __name__ == "__main__":
    main()
