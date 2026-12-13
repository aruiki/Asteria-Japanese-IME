"""当てにいく Tab の評価(製品と同じ session の経路、一時的なプロファイル。docs/adr/0094)。

使い方: python mozc/tools/tab_eval.py <session_handler_main.exe> <セット.json> <出力.json> [環境変数=値 ...]
  例: python mozc/tools/tab_eval.py D:/dev/mz-308/src/bazel-bin/session/session_handler_main.exe \\
        eval/sets/asteria-tab-bet-20261213.json tab.json KOTORI_LM_TAB_BET=0
読みごとに 110 ms 間隔で打ち、0.8 秒止まってから Tab。Tab の窓の上位 9 件に正解があるか、1 番目が正解か。
続けて Esc で戻して Space。Space の 1 番目と、Space の候補一覧(全部)に正解があるか。
"""
import json
import os
import queue
import re
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "eval" / "imebench"))
from imebench import to_romaji  # noqa: E402

EXE = Path(sys.argv[1]).resolve()
MODELS = os.environ.get("ASTERIA_MODELS", "C:/Program Files (x86)/Asteria")
# romaji があれば打ったキーとしてそのまま送る(英語をローマ字で打った問題)。正解は expected_output のどれか。
items = [(it["input"], it["expected_output"], it.get("romaji")) for it in json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))]
env = dict(os.environ, KOTORI_MODEL_DIR=MODELS, KOTORI_RUNTIME_DIR=MODELS)
env.update(dict(a.split("=", 1) for a in sys.argv[4:]))
lines = queue.Queue()
rows = []
with tempfile.TemporaryDirectory(prefix="tab-eval-", ignore_cleanup_errors=True) as profile:
    p = subprocess.Popen([str(EXE), "--dictionary=oss", "--profile=" + str(Path(profile) / "session")],
                         cwd=str(EXE) + ".runfiles/_main", env=env, stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, stderr=open(sys.argv[3] + ".stderr.txt", "wb"))
    threading.Thread(target=lambda: [lines.put(l.decode("utf-8", "replace").rstrip()) for l in p.stdout],
                     daemon=True).start()

    def send(command):
        p.stdin.write((command + "\nSHOW_OUTPUT\n").encode("utf-8"))
        p.stdin.flush()
        out, tail = [], False
        while True:
            line = lines.get(timeout=60)
            out.append(line)
            if tail and line.strip() == "}":
                return "\n".join(out)
            tail |= line.startswith("removed_candidate_words_for_debug {")

    def delay(text):
        m = re.search(r"delay_millisec: (\d+)", text)
        return int(m.group(1)) if m else None

    def settle(text, limit=6):
        t0 = time.monotonic()
        while delay(text) is not None and time.monotonic() - t0 < limit:
            time.sleep(delay(text) / 1000)
            text = send("KOTORI_REFRESH")
        return text

    def preedit(text):
        if "preedit {" not in text:
            return ""
        body = re.split(r"\n\w+ \{", text.split("preedit {", 1)[1], maxsplit=1)[0]
        return "".join(re.findall(r'^\s+value: "([^"\n]*)"', body, re.M))

    def window(text):
        if "candidate_window {" not in text:
            return None, []
        body = text.split("candidate_window {", 1)[1].split("\nall_candidate_words {", 1)[0]
        cat = re.search(r"\n  category: (\w+)", body)
        vals = []
        for v in re.findall(r'\n  Candidate \{[^}]*?\n    value: "([^"\n]*)"', body):
            if v not in vals:
                vals.append(v)
        return (cat.group(1) if cat else None), vals

    def all_words(text):
        if "all_candidate_words {" not in text:
            return []
        body = text.split("all_candidate_words {", 1)[1]
        return re.findall(r'\n    value: "([^"\n]*)"', body)

    send("SEND_KEY\tON\nSEND_KEYS\tai")
    time.sleep(8)
    send("SEND_KEY\tESC")
    for reading, answers, keys in items:
        romaji = keys or to_romaji(reading)
        answer = answers[0]
        for ch in romaji:
            text = send("SEND_KEY\t" + ch)
            time.sleep(0.11)
        time.sleep(0.3)
        text = settle(text)
        time.sleep(0.5)
        text = settle(send("KOTORI_REFRESH"))
        before_cat, before = window(text)
        t0 = time.monotonic()
        text = settle(send("SEND_KEY\tTab"))
        tab_ms = (time.monotonic() - t0) * 1000
        tab_top = preedit(text)
        _, tab_win = window(text)
        tab_all = all_words(text)
        send("SEND_KEY\tESC"); send("SEND_KEY\tESC"); send("SEND_KEY\tESC")
        for ch in romaji:
            text = send("SEND_KEY\t" + ch)
        text = settle(send("SEND_KEY\tSpace"))
        sp_top = preedit(text)
        sp_all = all_words(text)
        send("SEND_KEY\tESC"); send("SEND_KEY\tESC"); send("SEND_KEY\tESC")
        rows.append(dict(reading=reading, answer=answer, window_before=before_cat, before=before[:5],
                         tab_top=tab_top, tab_win=tab_win[:9], tab_top_ok=tab_top in answers,
                         tab_in9=any(a in tab_win[:9] for a in answers), tab_in_all=any(a in tab_all for a in answers), tab_ms=round(tab_ms),
                         space_top=sp_top, space_top_ok=sp_top in answers, space_in_all=any(a in sp_all for a in answers)))
        r = rows[-1]
        print(f"{reading}\t{answer}\tTab:{tab_top}{'○' if r['tab_top_ok'] else ('△' if r['tab_in9'] else '×')}"
              f"\tSpace:{sp_top}{'○' if r['space_top_ok'] else ('△' if r['space_in_all'] else '×')}\t{round(tab_ms)}ms",
              flush=True)
    p.stdin.close()
    p.wait(timeout=60)
Path(sys.argv[3]).write_text(json.dumps(rows, ensure_ascii=False, indent=1), encoding="utf-8")
n = len(rows)
s = lambda k: sum(r[k] for r in rows)
print(f"n={n} Tab1番目={s('tab_top_ok')} Tab上位9={s('tab_in9')} Tab一覧={s('tab_in_all')} "
      f"Space1番目={s('space_top_ok')} Space一覧={s('space_in_all')} 窓あり={sum(1 for r in rows if r['window_before'])}")
