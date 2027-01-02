"""JIS 配列のかな入力。読みを、打つキーの並びに直す(session_eval.py --kana と eval/sets/make_kana_typo.py で使う)。"""

# 段ごとの(Shift なしのキー, Shift と打ったときに届く字, そのままのかな, Shift と打ったかな)。左から。
# Shift+0 は字にならないので、Mozc の TIP は Shift なしの字を送る(win32/base/keyevent_handler.cc)。
ROWS = [
    list(zip("1234567890-^\\", "!\"#$%&'()0=~|", "ぬふあうえおやゆよわほへー", "ぬふぁぅぇぉゃゅょをほへー")),
    list(zip("qwertyuiop@[", "QWERTYUIOP`{", "たていすかんなにらせ゛゜", "たてぃすかんなにらせ゛「")),
    list(zip("asdfghjkl;:]", "ASDFGHJKL+*}", "ちとしはきくまのりれけむ", "ちとしはきくまのりれけ」")),
    list(zip("zxcvbnm,./\\", "ZXCVBNM<>?_", "つさそひこみもねるめろ", "っさそひこみも、。・ろ")),
]
VOICED = dict(zip("がぎぐげござじずぜぞだぢづでどばびぶべぼゔ", "かきくけこさしすせそたちつてとはひふへほう"))
HALF_VOICED = dict(zip("ぱぴぷぺぽ", "はひふへほ"))
# かな → (段, 列, Shift)
PLACE = {}
for _row, _keys in enumerate(ROWS):
    for _col, (_, _, _plain, _shifted) in enumerate(_keys):
        PLACE.setdefault(_plain, (_row, _col, False))
        PLACE.setdefault(_shifted, (_row, _col, True))
# 英字 → (段, 列, Shift)。かな入力のまま打った英単語(docs/adr/0141)
LETTERS = {c: (_row, _col, c.isupper())
           for _row, _keys in enumerate(ROWS) for _col, _key in enumerate(_keys) for c in _key[:2] if c.isascii() and c.isalpha()}


def strokes(reading):
    """読み(ひらがな)を、打つキー [(段, 列, Shift)] にする。かな入力で打てない字があれば None。"""
    out = []
    for c in reading:
        base, mark = (VOICED[c], "゛") if c in VOICED else (HALF_VOICED[c], "゜") if c in HALF_VOICED else (c, "")
        for k in base + mark:
            place = PLACE.get(k) or LETTERS.get(k)
            if place is None:
                return None
            out.append(place)
    return out


def kana(typed):
    """打ったキーの、1 キーごとのかな(濁点は前の字と分けたまま)。"""
    return "".join(ROWS[r][c][3 if shift else 2] for r, c, shift in typed)


def keys(typed):
    """打ったキーの、TIP から届く字の並び。"""
    return "".join(ROWS[r][c][1 if shift else 0] for r, c, shift in typed)


def neighbors(row, col):
    """隣のキー(左右と、上下の段)。上の段ほど、半キーずつ左へずれて並ぶ。"""
    around = [(row, col - 1), (row, col + 1), (row - 1, col), (row - 1, col + 1), (row + 1, col - 1), (row + 1, col)]
    return [(r, c) for r, c in around if 0 <= r < len(ROWS) and 0 <= c < len(ROWS[r])]
