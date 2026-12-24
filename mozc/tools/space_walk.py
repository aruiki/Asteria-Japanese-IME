"""変換した後に Space を続けて押し、文・フォーカスの文節・候補の窓が毎回どう変わるかを記録する(2026-12-24)。

session_eval.py は変換の 1 番目の文だけを見る。この道具は、その後の動きを見る。
  - 変換した直後に、どの文節にフォーカスがあるか。1 番目の文が間違っていたとき、それは本当に間違っている文節か。
  - Space を続けて押すと、どの文がどの順に出るか。正しい文にたどり着くまでに何回押すか。

使い方:
  python mozc/tools/space_walk.py <session_handler_main> --data セット.json --out 結果.json [--presses 20]
      [--wrong-only] [--context] [--config 名前=値] [KOTORI_LM_DEVICE=cpu]
  python mozc/tools/space_walk.py --show 結果.json          # 1 問ずつ、押すごとの文とフォーカスを出す
  python mozc/tools/space_walk.py --summary 結果.json ...   # フォーカスの当たりと、押した回数の表を、まとめて出す
  python mozc/tools/space_walk.py --same 前.json 後.json    # 2 つの記録が同じか(設定オフの動きの確認に使う)

確定はしない(学習させない)。打ち終えたらすぐ Space を押し、AI の結果が届くまで製品と同じ間隔で取り直す。
"""
import argparse
import difflib
import json
import os
from pathlib import Path
import queue
import re
import subprocess
import sys
import tempfile
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "eval" / "imebench"))
sys.path.insert(0, str(Path(__file__).resolve().parent))


def parse(text):
    """プロトコルバッファーのテキスト形式を、{名前: [値, ...]} の入れ子にする。"""
    root = {}
    stack = [root]
    for line in text.splitlines():
        line = line.strip()
        if line.endswith("{"):
            child = {}
            stack[-1].setdefault(line[:-1].strip().rstrip(":"), []).append(child)
            stack.append(child)
        elif line == "}":
            if len(stack) > 1:
                stack.pop()
        elif ": " in line:
            name, value = line.split(": ", 1)
            if value.startswith('"'):
                value = json.loads(value) if "\\" not in value else unescape(value)
            stack[-1].setdefault(name, []).append(value)
    return root


def unescape(value):
    raw = re.sub(r"\\([0-7]{3})", lambda m: chr(int(m.group(1), 8)), value[1:-1])
    raw = raw.replace('\\"', '"').replace("\\'", "'").replace("\\n", "\n").replace("\\\\", "\\")
    try:
        return raw.encode("latin-1").decode("utf-8")
    except UnicodeError:
        return raw


def state_of(text):
    """画面に出ているもの(文節ごとの表記、フォーカスの文節、窓の中身)。"""
    tree = parse(text)
    out = (tree.get("output") or [tree])[0]
    preedit = (out.get("preedit") or [{}])[0]
    segments = preedit.get("Segment", preedit.get("segment", []))
    focus = next((i for i, s in enumerate(segments) if s.get("annotation", [""])[0] == "HIGHLIGHT"), None)
    window = (out.get("candidate_window") or [{}])[0]
    return dict(
        segments=[s.get("value", [""])[0] for s in segments],
        keys=[s.get("key", [""])[0] for s in segments],
        focus=focus,
        window=[c.get("value", [""])[0] for c in window.get("candidate", window.get("Candidate", []))],
        focused=window.get("focused_index", [None])[0],
        position=window.get("position", [None])[0],
    )


class Session:
    """session_handler_main を 1 つ動かし、製品と同じ順にキーを送る。"""

    def __init__(self, exe, models, env, configs, ai_state, warm, log=""):
        import eval_ai
        eval_ai.check_models(models)
        exe = Path(exe).resolve()
        self.tmp = tempfile.TemporaryDirectory(prefix="asteria-space-walk-", ignore_cleanup_errors=True)
        self.profile = Path(self.tmp.name) / "session"
        self.lines = queue.Queue()
        self.log_path = Path(log) if log else Path(self.tmp.name) / "stderr.txt"
        self.log = open(self.log_path, "wb")
        self.p = subprocess.Popen(
            [str(exe), "--dictionary=oss", "--profile=" + str(self.profile)], cwd=str(exe) + ".runfiles/_main",
            env=dict(os.environ, KOTORI_MODEL_DIR=models, KOTORI_RUNTIME_DIR=models, **env),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log)
        threading.Thread(target=self._read, daemon=True).start()
        for item in configs:
            name, value = item.split("=", 1)
            self.send("SET_CONFIG\t" + name + "\t" + value)
        self.send("SEND_KEY\tON\nSEND_KEYS\tai")
        time.sleep(warm)
        self.send("SEND_KEY\tESC")
        if ai_state != "any":
            state = eval_ai.wait_ai(self.profile, lambda: (self.send("SEND_KEYS\tai"), self.send("SEND_KEY\tESC")),
                                    allow=tuple(ai_state.split(",")))
            print(f"AI: {state}", file=sys.stderr)

    def _read(self):
        for line in self.p.stdout:
            self.lines.put(line.decode("utf-8", "replace").rstrip())
        self.lines.put(None)

    def send(self, command):
        self.p.stdin.write((command + "\nSHOW_OUTPUT\n").encode("utf-8"))
        self.p.stdin.flush()
        out, tail = [], False
        deadline = time.monotonic() + 60
        while True:
            line = self.lines.get(timeout=max(.01, deadline - time.monotonic()))
            if line is None:
                self.log.flush()
                err = self.log_path.read_text(encoding="utf-8", errors="replace")
                raise RuntimeError("session_handler_main が終わった\n" + "\n".join(err.splitlines()[-40:]))
            out.append(line)
            if tail and line.strip() == "}":
                return "\n".join(out)
            tail |= line.startswith("removed_candidate_words_for_debug {")

    def settle(self, text, limit=10):
        """サーバーが返す間隔で取り直しを送り、予約がなくなるまで待つ(製品の TIP と同じ)。"""
        start = time.monotonic()
        while time.monotonic() - start < limit:
            m = re.search(r"delay_millisec: (\d+)", text)
            if m is None:
                break
            time.sleep(int(m.group(1)) / 1000)
            text = self.send("KOTORI_REFRESH")
        return text

    def key(self, name, option=""):
        return self.send(f"SEND_KEY_WITH_OPTION\t{name}\t{option}" if option else f"SEND_KEY\t{name}")

    def close(self):
        self.p.stdin.close()
        self.p.wait(timeout=60)
        self.log.close()
        self.tmp.cleanup()


def option_of(context):
    if not context:
        return ""
    return 'context.preceding_text="' + context.replace("\\", "\\\\").replace('"', '\\"') + '"'


def walk(session, item, presses, context, settle_after, wrong_only):
    """1 問: 打つ → Space → 続けて Space。押すごとの画面を返す。"""
    from imebench import to_romaji
    romaji = item.get("romaji") or to_romaji(item["input"])
    if romaji is None:
        return dict(index=item["index"], skipped=True)
    option = option_of(item.get("context_text", "") if context else "")
    if option:
        for ch in romaji:
            text = session.key(ch, option)
    else:
        text = session.send("SEND_KEYS\t" + romaji)
    start = time.monotonic()
    text = session.settle(session.key("Space", option))
    wait_ms = (time.monotonic() - start) * 1000
    states = [state_of(text)]
    expected = item.get("expected_output") or []
    shown = ["".join(states[0]["segments"])]
    slowest = 0.0
    while len(states) <= presses and not (wrong_only and shown[0] in expected):
        if settle_after:
            time.sleep(settle_after / 1000)
        sent = time.monotonic()
        text = session.settle(session.key("Space", option))
        slowest = max(slowest, (time.monotonic() - sent) * 1000)
        state = state_of(text)
        states.append(state)
        shown.append("".join(state["segments"]))
        if shown[-1] in expected or (shown[-1] == shown[0] and state["focused"] in ("0", None)):
            break
    session.key("ESC")
    session.key("ESC")
    return dict(index=item["index"], input=item["input"], context_text=item.get("context_text", ""),
                expected=expected, top1=shown[0], ok=shown[0] in expected, wait_ms=round(wait_ms, 1),
                space_ms=round(slowest, 1), states=states)


def wrong_segments(row):
    """1 番目の文のうち、正しい文と字が違う文節の番号(正しい文が複数あれば、違いの一番少ないもの)。"""
    segments = row["states"][0]["segments"]
    top = "".join(segments)
    best = None
    for answer in row["expected"]:
        bad = set()
        for op, i1, i2, _, _ in difflib.SequenceMatcher(None, top, answer, autojunk=False).get_opcodes():
            if op == "equal":
                continue
            at = 0
            for n, value in enumerate(segments):
                end = at + len(value)
                if (i1 < end and i2 > at) or (i1 == i2 and at <= i1 <= end and (i1 < end or n == len(segments) - 1)):
                    bad.add(n)
                at = end
        if best is None or len(bad) < len(best):
            best = bad
    return best or set()


def presses_to_answer(row, words=False):
    """正しい文が出るまでに(変換の後で)Space を押した回数。出なければ None。words なら、言葉が合っていれば正しい。"""
    for n, state in enumerate(row["states"]):
        text = "".join(state["segments"])
        if text in row["expected"] or (words and not meaning_is_wrong(text, row)):
            return n
    return None


def meaning_is_wrong(text, row):
    """字の好みだけの違い(茶碗 / 茶わん)ではなく、言葉そのものが違う(箸 / 橋)か。Sudachi がなければ偽。"""
    try:
        from lenient_score import classify
    except ImportError:
        return False
    return classify(text, row["expected"]) == "meaning"


def table(name, wrong, words=False, cap=21):
    """1 番目が違っていた文だけの表。届かなかった文は、cap 回押したものとして平均に入れる。"""
    if not wrong:
        return
    pct = lambda a, b: f"{a / b * 100:.1f}%" if b else "-"
    multi = [r for r in wrong if len(r["states"][0]["segments"]) >= 2]
    hit = sum(r["states"][0]["focus"] in wrong_segments(r) for r in multi)
    first = sum(0 in wrong_segments(r) for r in multi)
    presses = [presses_to_answer(r, words) for r in wrong]
    print(f"  {name}: {len(wrong)} 問(文節が 2 つ以上 {len(multi)} 問)")
    print(f"    太い線が、違っている文節に当たった {hit}/{len(multi)}({pct(hit, len(multi))})"
          f"  先頭の文節が違っている {first}/{len(multi)}({pct(first, len(multi))})")
    print("    正しい文が出るまでの Space  " +
          " ".join(f"{n}回:{pct(sum(p is not None and p <= n for p in presses), len(wrong))}"
                   for n in (1, 2, 3, 5, 8, 12, 20)) +
          f"  平均 {sum(min(cap, p if p is not None else cap) for p in presses) / len(wrong):.2f} 回")


def summarize(*paths):
    rows = [r for path in paths for r in json.loads(Path(path).read_text(encoding="utf-8")) if not r.get("skipped")]
    wrong = [r for r in rows if not r["ok"]]
    print("\n".join(map(str, paths)) + f"\n  1 番目が正しい {len(rows) - len(wrong)}/{len(rows)}")
    table("1 番目が違う文ぜんぶ", wrong)
    table("そのうち、言葉の間違い", [r for r in wrong if meaning_is_wrong(r["top1"], r)], words=True)
    print(f"  変換した直後に候補の窓が開いた文 {sum(bool(r['states'][0]['window']) for r in rows)} 問")
    waits = sorted(r["wait_ms"] for r in rows)
    spaces = sorted(r["space_ms"] for r in rows if len(r["states"]) > 1)
    at = lambda values, q: values[min(len(values) - 1, int(len(values) * q))]
    if waits:
        print(f"  Space から変換が出るまで 中央値 {at(waits, .5):.0f} ms、95% {at(waits, .95):.0f} ms")
    if spaces:
        print(f"  続けて押した Space(文ごとの一番遅いもの) 中央値 {at(spaces, .5):.0f} ms、95% {at(spaces, .95):.0f} ms")


def show(path, limit):
    for r in json.loads(Path(path).read_text(encoding="utf-8")):
        if r.get("skipped"):
            continue
        print(f"\n{r['index']} {r['input']}  正しい文: {' / '.join(r['expected'])}{'' if r['ok'] else '  ★1 番目が違う'}")
        for n, s in enumerate(r["states"][:limit]):
            text = "|".join(f"【{v}】" if i == s["focus"] else v for i, v in enumerate(s["segments"]))
            window = f"   窓[{s['focused']}]: " + " ".join(s["window"][:9]) if s["window"] else ""
            print(f"  {n:2} {text}{window}")


def same(before, after):
    a, b = (json.loads(Path(p).read_text(encoding="utf-8")) for p in (before, after))
    keep = lambda r: (r["index"], r.get("states"))
    diff = [(x, y) for x, y in zip(a, b) if keep(x) != keep(y)]
    print(f"{len(a)} 問と {len(b)} 問、違うもの {len(diff)} 問")
    for x, y in diff[:10]:
        n = next((i for i, (s, t) in enumerate(zip(x["states"], y["states"])) if s != t), None)
        print(f"  {x['index']} {x['input']} 押した回数 {n}: {x['states'][n or 0]} → {y['states'][n or 0]}")
    return 1 if diff or len(a) != len(b) else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exe", nargs="?")
    ap.add_argument("--data", action="append", default=[])
    ap.add_argument("--out", default="")
    ap.add_argument("--presses", type=int, default=20)
    ap.add_argument("--n", type=int, default=0)
    ap.add_argument("--wrong-only", action="store_true", help="1 番目が正しい文では、続けて押さない(速い)")
    ap.add_argument("--only", default="", help="この字を含む読みの問題だけ")
    ap.add_argument("--context", action="store_true")
    ap.add_argument("--models", default="")
    ap.add_argument("--ai-state", default="llm")
    ap.add_argument("--warm", type=float, default=8)
    ap.add_argument("--config", action="append", default=[])
    ap.add_argument("--gap", type=float, default=0, help="Space と Space の間に手を止める時間(ms)")
    ap.add_argument("--log", default="", help="変換サーバーの標準エラーを残すファイル")
    ap.add_argument("--show", default="")
    ap.add_argument("--limit", type=int, default=12)
    ap.add_argument("--summary", nargs="*", default=[])
    ap.add_argument("--same", nargs=2)
    args, extra = ap.parse_known_args()
    if args.show:
        return show(args.show, args.limit)
    if args.summary:
        return summarize(*args.summary)
    if args.same:
        return same(*args.same)
    if not args.exe or not args.data or not args.out:
        ap.error("exe と --data と --out が要る")
    import eval_ai
    items = [it for path in args.data for it in json.loads(Path(path).read_text(encoding="utf-8"))]
    items = [it for it in items if args.only in it["input"]]
    items = items[: args.n] if args.n else items
    session = Session(args.exe, args.models or eval_ai.default_models(), dict(e.split("=", 1) for e in extra if "=" in e),
                      args.config, args.ai_state, args.warm, args.log)
    try:
        rows = [walk(session, it, args.presses, args.context, args.gap, args.wrong_only) for it in items]
    finally:
        session.close()
    Path(args.out).write_text(json.dumps(rows, ensure_ascii=False), encoding="utf-8")
    summarize(args.out)
    return None


if __name__ == "__main__":
    sys.exit(main())
