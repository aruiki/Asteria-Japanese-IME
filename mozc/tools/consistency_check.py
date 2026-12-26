"""同じ文を、どう打っても同じ答えになるかを測る(カード 89、2026-11-03。打ち方を足した、2026-12-26)。

実際の IME と同じセッションの経路(session_handler_main)で打ち、打ち方ごとの答えを「すぐ」と比べる。

| 打ち方 | 何をするか | 同じとみなす条件 |
| --- | --- | --- |
| すぐ | 打ち終えてすぐ Space | (比べる元) |
| 2回目 | 「すぐ」を取り消して、もう一度すぐ Space | 1 番目が同じ |
| 待つ | 打ち終えて --wait 秒待ってから Space(先回りの変換が終わった後) | 1 番目が同じ |
| 学習あり | --profile のフォルダ(利用者の学習のコピー)を入れて、すぐ Space | 1 番目が同じ |
| 句点 | 文末に「。」を付けて Space | 「。」を除いて 1 番目が同じ |
| 自動 | 句読点で自動変換する設定で、「。」まで打つ(Space は押さない) | 「。」を除いて同じ |
| 打ち直し | 途中で 1 文字打ち間違え、Backspace で消して続ける | 1 番目が同じ |
| 前の文 | 関係のない文が前にある所で打つ(もともと前の文がある問は除く) | 1 番目が同じ |
| Tab | 手を止めてから Tab | 窓の上の 2 つに「すぐ」の 1 番目がある |
| ライブ | ライブ変換で、表示が落ち着いてから Enter(Space は押さない) | 確定した文が同じ |
| 文節 | 「すぐ」の文節ごとに Space と Enter で確定していく | つないだ文が同じ |
| 選び直し | 正しい文を選んで変換キー | 選んだ文のまま変わらない |
| 間違いから | 「すぐ」の次に出る文を選んで変換キー、続けて Space | 変換キーでは変わらず、Space で「すぐ」の 1 番目になる |

「文節」は、後ろの文を見ずに決めるので、同じにならない文があるのは当たり前。ほかの打ち方は、同じになるべきもの。
「文節」のほかは確定しない(Esc で取り消す)ので学習しない。「文節」と「ライブ」は学習しない設定で確定する。
前の文はセットの context_text を、すべてのキーに付けて渡す。打ち方の組ごとに変換サーバーを起動し直す(1 つずつ動かす)。

使い方: python mozc/tools/consistency_check.py <session_handler_main> --data セット.json [...] --out 結果.json
        [--routes 句点,Tab] [--every 5] [--profile 学習のフォルダ] [--models モデルの場所] [--gap-ms 30]
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "eval" / "imebench"))
from imebench import to_romaji  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
import candidate_order  # noqa: E402
import eval_ai  # noqa: E402

BASE = "すぐ"
# 動かす組: (設定, 打ち方)。同じ組の打ち方は、1 つの変換サーバーで続けて打つ。計算済みの答えを使い回して差が隠れないように、
# 同じ読みを同じ条件で打つもの(すぐ・待つ・打ち直し・Tab)は組を分ける(2回目 は、使い回しも含めて同じ答えかを見る)。
GROUPS = [
    ([], [BASE, "2回目", "句点", "前の文", "選び直し", "間違いから"]),
    ([], ["待つ"]),
    ([], ["学習あり"]),
    ([], ["打ち直し"]),
    (["use_auto_conversion=true"], ["自動"]),
    ([], ["Tab"]),
    (["kotori_live_conversion=true", "history_learning_level=NO_HISTORY"], ["ライブ"]),
    (["history_learning_level=NO_HISTORY"], ["文節"]),
]
ROUTES = [r for _, routes in GROUPS for r in routes]
# 答えの手がかりにならない、ふつうの文。
UNRELATED = ("お世話になっております。", "今日はいい天気ですね。", "ありがとうございました。")


def quoted(text):
    # 文字列の項目はテキスト形式で引用符が要る(session_handler_tool の規則)。
    return 'context.preceding_text="' + text.replace("\\", "\\\\").replace('"', '\\"') + '"' if text else ""


def segments(text):
    """未確定の文節の [(読み, 表示)]。"""
    if "preedit {" not in text:
        return []
    body = re.split(r"\n\w+ \{", text.split("preedit {", 1)[1], maxsplit=1)[0]
    values = re.findall(r'^\s+value: "([^"\n]*)"', body, re.M)
    keys = re.findall(r'^\s+key: "([^"\n]*)"', body, re.M)
    return list(zip(keys, values)) if len(keys) == len(values) else [("", v) for v in values]


def preedit(text):
    return "".join(v for _, v in segments(text))


def committed(text):
    m = re.search(r'^result \{[^}]*?^\s+value: "([^"\n]*)"', text, re.M | re.S)
    return m.group(1) if m else ""


class Session(candidate_order.Session):
    def __init__(self, exe, models, profile=None, config=()):
        real = subprocess.Popen

        def popen(args, **kwargs):
            # 学習のコピーを、このセッションのプロファイルにする(元のフォルダには書かない)。
            if profile:
                d = tempfile.mkdtemp()
                shutil.copytree(profile, d + "/s")
                args = [a if not a.startswith("--profile=") else "--profile=" + d + "/s" for a in args]
            self.profile = next(a.split("=", 1)[1] for a in args if a.startswith("--profile="))
            return real(args, **kwargs)

        candidate_order.subprocess.Popen = popen
        try:
            super().__init__(exe, models, list(config))
        finally:
            candidate_order.subprocess.Popen = real

    def key(self, key, option):
        return self.send("SEND_KEY_WITH_OPTION\t" + key + "\t" + option if option else "SEND_KEY\t" + key)

    def escape(self):
        for _ in range(3):
            self.send("SEND_KEY\tESC")

    def typed(self, keys, option, gap, wait=0):
        """キーを 1 つずつ送る。間に予約の時刻が来たら取り直しを送る(TIP と同じ)。"""
        text = ""
        for ch in keys:
            text = self.key(ch, option)
            until = time.monotonic() + gap
            while time.monotonic() < until:
                d = candidate_order.delay(text)
                if d is None or time.monotonic() + d / 1000 > until:
                    break
                time.sleep(d / 1000)
                text = self.send("KOTORI_REFRESH")
            time.sleep(max(0, until - time.monotonic()))
        if wait:
            end = time.monotonic() + wait
            while time.monotonic() < end:
                d = candidate_order.delay(text)
                time.sleep(min(d / 1000 if d is not None else 0.1, max(0, end - time.monotonic())))
                if d is not None:
                    text = self.send("KOTORI_REFRESH")
        return text

    def converted(self, keys, option, gap, wait=0):
        self.typed(keys, option, gap, wait)
        return self.settle(self.key("Space", option), limit=10.0)

    def top(self, romaji, option, gap, wait):
        shown = preedit(self.converted(romaji, option, gap, wait))
        self.escape()
        return shown


def slip(reading):
    """途中で「か」と打ち間違えて Backspace で消す打ち方。かなの切れ目で分けられない読みは None。"""
    p = len(reading) // 2
    while p < len(reading) and (reading[p] in "ぁぃぅぇぉゃゅょゎー" or reading[p - 1] in "っッんン"):
        p += 1
    if not 0 < p < len(reading):
        return None
    a, b = to_romaji(reading[:p]), to_romaji(reading[p:])
    return [*a, "k", "a", "Backspace", *b] if a and b else None


def run(route, s, it, args, base):
    """(出た文, 同じか)。その打ち方で試せない問は None。"""
    romaji, gap = it["romaji"], args.gap_ms / 1000
    option = quoted(it["context"])
    if route in (BASE, "2回目", "学習あり"):
        shown = s.top(romaji, option, gap, 0)
        return shown, base is None or shown == base
    if route == "待つ":
        shown = s.top(romaji, option, gap, args.wait)
        return shown, shown == base
    if route == "句点":
        if romaji[-1] in ".!?":
            return None
        shown = s.top(romaji + ".", option, gap, 0)
        shown = shown[:-1] if shown.endswith("。") else shown
        return shown, shown == base
    if route == "自動":
        if romaji[-1] in ".!?":
            return None
        shown = preedit(s.settle(s.typed(romaji + ".", option, gap), limit=10.0))
        s.escape()
        shown = shown[:-1] if shown.endswith("。") else shown
        return shown, shown == base
    if route == "打ち直し":
        keys = None if it["keys_given"] else slip(it["input"])
        if keys is None:
            return None
        shown = s.top(keys, option, gap, 0)
        return shown, shown == base
    if route == "前の文":
        if it["context"]:
            return None
        shown = s.top(romaji, quoted(UNRELATED[it["n"] % len(UNRELATED)]), gap, 0)
        return shown, shown == base
    if route == "Tab":
        s.settle(s.typed(romaji, option, gap), limit=5.0)
        time.sleep(0.3)
        text = s.settle(s.key("Tab", option), limit=5.0)
        head = candidate_order.candidates(text)[:2] or [preedit(text)]
        s.escape()
        return " / ".join(head), base in head
    if route == "ライブ":
        s.settle(s.typed(romaji, option, gap), limit=5.0)
        shown = committed(s.key("Enter", option))
        s.send("RESET_CONTEXT")
        return shown, shown == base
    if route == "文節":
        s.send("RESET_CONTEXT")
        parts = [k for k, _ in segments(s.converted(romaji, option, gap))]
        s.escape()
        keys = [to_romaji(k) if k else None for k in parts]
        if len(keys) < 2 or None in keys:
            return None
        before, out = it["context"], []
        for k in keys:
            s.converted(k, quoted(before), gap)
            out.append(committed(s.key("Enter", quoted(before))))
            before += out[-1]
        s.send("RESET_CONTEXT")
        return "|".join(out), "".join(out) == base
    if route == "選び直し":
        text = it["expected"][0] if it["expected"] else base
        s.send("SET_SELECTION_TEXT\t" + text)
        shown = preedit(s.settle(s.key("Henkan", option), limit=10.0))
        s.escape()
        return shown, shown == text
    if route == "間違いから":
        s.converted(romaji, option, gap)
        wrong = preedit(s.settle(s.key("Space", option), limit=5.0))
        s.escape()
        if wrong in ("", base):
            return None
        s.send("SET_SELECTION_TEXT\t" + wrong)
        kept = preedit(s.settle(s.key("Henkan", option), limit=10.0))
        shown = preedit(s.settle(s.key("Space", option), limit=5.0))
        s.escape()
        return shown if kept == wrong else kept + " → " + shown, kept == wrong and shown == base
    raise SystemExit("知らない打ち方: " + route)


def load(paths, every):
    items = []
    for path in paths:
        for i, it in enumerate(json.load(open(path, encoding="utf-8"))):
            if i % every:
                continue
            romaji = it.get("romaji") or to_romaji(it["input"])
            if not romaji:
                continue
            reading, expected = it["input"], list(it.get("expected_output") or [])
            # 「。」のある・なしを比べるので、「。」で終わる問は、取ってから始める。
            if not it.get("romaji") and reading.endswith("。"):
                reading, romaji = reading[:-1], to_romaji(reading[:-1])
                expected = [e[:-1] if e.endswith("。") else e for e in expected]
            items.append(dict(n=len(items), index=it.get("index"), input=reading, romaji=romaji, expected=expected,
                              keys_given=bool(it.get("romaji")), context=it.get("context_text", "")))
    return items


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exe", type=Path)
    ap.add_argument("--data", required=True, nargs="+")
    ap.add_argument("--out", required=True)
    ap.add_argument("--routes", default="", help="試す打ち方(「,」区切り)。省くと全部")
    ap.add_argument("--every", type=int, default=1, help="何問おきに試すか")
    ap.add_argument("--profile")
    ap.add_argument("--models", default=eval_ai.default_models())
    ap.add_argument("--wait", type=float, default=1.5)
    ap.add_argument("--gap-ms", type=float, default=30)
    ap.add_argument("--warm", type=float, default=15)
    args, extra = ap.parse_known_args()
    os.environ.update(dict(e.split("=", 1) for e in extra if "=" in e))
    eval_ai.check_models(args.models)
    wanted = args.routes.split(",") if args.routes else [r for r in ROUTES if r != "学習あり" or args.profile]
    unknown = [r for r in wanted if r not in ROUTES]
    if unknown or ("学習あり" in wanted and not args.profile):
        raise SystemExit(f"打ち方が違う: {unknown or '学習あり には --profile が要る'}(使えるもの: {','.join(ROUTES)})")
    wanted = [r for r in ROUTES if r == BASE or r in wanted]
    items = load(args.data, args.every)
    exe = args.exe.resolve()
    rows = [dict(index=it["index"], input=it["input"], context_text=it["context"], expected=it["expected"],
                 tops={}, same={}, ok={}) for it in items]
    for config, routes in GROUPS:
        routes = [r for r in routes if r in wanted]
        if not routes:
            continue
        s = Session(exe, args.models, args.profile if "学習あり" in routes else None, config)
        s.send("SEND_KEYS\tai")
        time.sleep(args.warm)
        s.send("SEND_KEY\tESC")
        eval_ai.wait_ai(s.profile, lambda: (s.send("SEND_KEYS\tai"), s.send("SEND_KEY\tESC")))
        for it, row in zip(items, rows):
            for route in routes:
                got = run(route, s, it, args, row["tops"].get(BASE))
                if got is None:
                    continue
                shown, same = got
                row["tops"][route], row["same"][route] = shown, same
                row["ok"][route] = (any(e in shown.split(" / ") for e in it["expected"]) if route == "Tab"
                                    else shown.replace("|", "") in it["expected"])
        s.close()
        print("済み:", ",".join(routes), file=sys.stderr, flush=True)
    for row in rows:
        row["consistent"] = all(row["same"].values())
    json.dump(rows, open(args.out, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    n = len(rows)
    print(f"{' '.join(args.data)}: 問 {n} どの打ち方でも同じ {sum(r['consistent'] for r in rows)}")
    print("打ち方\t試した\t同じ\t正解\t「すぐ」だけ正解\tこの打ち方だけ正解")
    for route in wanted:
        tried = [r for r in rows if route in r["tops"]]
        print(route, len(tried), sum(r["same"][route] for r in tried), sum(r["ok"][route] for r in tried),
              sum(r["ok"][BASE] and not r["ok"][route] for r in tried),
              sum(r["ok"][route] and not r["ok"][BASE] for r in tried), sep="\t")
    for route in wanted:
        for r in rows:
            if route in r["same"] and not r["same"][route]:
                was = r["expected"][0] if route == "選び直し" and r["expected"] else r["tops"][BASE]
                mark = ("○" if r["ok"][BASE] else "×") + "→" + ("○" if r["ok"][route] else "×")
                print(f"  {route}\t{r['index']}\t{mark}\t{was}\t→\t{r['tops'][route]}")


if __name__ == "__main__":
    main()
