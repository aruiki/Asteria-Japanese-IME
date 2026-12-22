"""表記ゆれを同一とみなす採点（完全一致と並べて報告する、2026-10-23）。

実際の文から作った評価では、正解は書き手の表記の好みの1つにすぎない（見たり/観たり、わかる/分かる）。
Sudachiの正規化表記(normalized_form、短単位)の並びと読みが、正解のいずれかと一致すれば「表記ゆれ一致」とする。
意味の違う同音語（注射/駐車、効く/聞く）は正規化表記が異なるので正解にならない。
規則は開発用セットの外れを見た後に定めた。判定用セットにはこの規則を固定して一度だけ使う。

classify は 1 問を「一致 / 書き方の違い / 意味の間違い」に分ける(2026-12-22、カード 101)。lenient_ok との違い:
- かなと漢字だけの違い(なんで / 何で、わたし / 私、打つ / うつ)は、語の切れ方が変わっても書き方の違いとする。
- Sudachi の正規化がまとめてしまう、意味の違う語(測る / 計る、会う / 遭う、効く / 利く)は意味の間違いとする。

使い方（SudachiPyを入れたPythonで）: python mozc/tools/lenient_score.py 結果.json [...]
"""
import difflib
import json
import sys
import unicodedata

from sudachipy import dictionary, tokenizer

_DICT = dictionary.Dictionary()
_TOKENIZER = _DICT.tokenizer() if hasattr(_DICT, "tokenizer") else _DICT.create()
_MODE = tokenizer.Tokenizer.SplitMode.A


def key(text):
    text = unicodedata.normalize("NFKC", text)
    ms = _TOKENIZER.tokenize(text, _MODE)
    return tuple(m.normalized_form() for m in ms), "".join(m.reading_form() for m in ms)


def lenient_ok(top1, expected):
    if top1 in expected:
        return True
    k = key(top1)
    return any(key(e) == k for e in expected)


# Sudachi の正規化表記は同じでも、意味で書き分ける語の組(辞書形)。どの組にも入らない語の違い
# (見る / 観る、生まれる / 産まれる、止まる / 停まる)は書き手の好みとみなす。
DISTINCT = [
    {"測る", "計る", "量る"}, {"会う", "遭う"}, {"取る", "執る"}, {"上げる", "揚げる", "挙げる"},
    {"上がる", "揚がる", "挙がる"}, {"効く", "利く"}, {"見る", "診る"},
]


def _words(text):
    """(表記, 辞書形, 正規化表記, 読み, 助詞・助動詞か) の並び。"""
    out = []
    for m in _TOKENIZER.tokenize(text, _MODE):
        out.append((m.surface(), m.dictionary_form(), m.normalized_form(), m.reading_form(),
                    m.part_of_speech()[0] in ("助詞", "助動詞")))
    return out


def _is_kana(text):
    return bool(text) and all("\u3041" <= c <= "\u30ff" for c in text)


def _to_katakana(text):
    return "".join(chr(ord(c) + 0x60) if "\u3041" <= c <= "\u3096" else c for c in text)


def _reading(words):
    return "".join(_to_katakana(w[0]) if _is_kana(w[0]) else w[3] for w in words)


def _distinct(a, b):
    return a != b and any(a in group and b in group for group in DISTINCT)


def _same_meaning(got, want):
    """違う所を語の単位で取り出し、どれも書き方の違いなら真。"""
    a, b = _words(got), _words(want)
    sm = difflib.SequenceMatcher(None, [w[0] for w in a], [w[0] for w in b], autojunk=False)
    for tag, i1, i2, j1, j2 in sm.get_opcodes():
        if tag == "equal":
            continue
        x, y = a[i1:i2], b[j1:j2]
        if len(x) == len(y) and any(_distinct(p[1], q[1]) for p, q in zip(x, y)):
            return False
        if [w[2] for w in x] == [w[2] for w in y]:
            continue
        # かなで書いたか漢字で書いたかだけの違い。漢字どうしの違いは、読みが同じでも意味の間違いとする。
        sx, sy = "".join(w[0] for w in x), "".join(w[0] for w in y)
        if not (sx and sy and _reading(x) == _reading(y)):
            return False
        # 「消してね」と「消して寝」は、かなと漢字の違いでも意味が変わる。
        if len(x) == len(y) and any(p[4] != q[4] for p, q in zip(x, y)):
            return False
        for t, p1, p2, q1, q2 in difflib.SequenceMatcher(None, sx, sy, autojunk=False).get_opcodes():
            if t == "replace" and not (_is_kana(sx[p1:p2]) or _is_kana(sy[q1:q2])):
                return False
    return True


def classify(top1, expected):
    """"exact"(一致)・"notation"(書き方の違い)・"meaning"(意味の間違い)。"""
    if top1 in expected:
        return "exact"
    got = unicodedata.normalize("NFKC", top1 or "")
    wants = [unicodedata.normalize("NFKC", e) for e in expected]
    if got in wants or any(_same_meaning(got, w) for w in wants):
        return "notation"
    return "meaning"


def main():
    for path in [a for a in sys.argv[1:] if not a.startswith("--")]:
        rows = [r for r in json.load(open(path, encoding="utf-8")) if not r.get("skipped")]
        strict = sum(bool(r["ok"]) for r in rows)
        lenient = [r for r in rows if lenient_ok(r["top1"], r["expected"])]
        kinds = ["exact" if r["ok"] else classify(r["top1"], r["expected"]) for r in rows]
        print(f"{path}: 完全一致 {strict}/{len(rows)}  表記ゆれ一致 {len(lenient)}/{len(rows)}"
              f"  書き方の違い {kinds.count('notation')}  意味の間違い {kinds.count('meaning')}")
        if "--show" in sys.argv:
            for r, kind in zip(rows, kinds):
                if kind != "exact":
                    print("   ", {"notation": "書き方", "meaning": "意味"}[kind], r["top1"], "|", r["expected"][0])


if __name__ == "__main__":
    main()
