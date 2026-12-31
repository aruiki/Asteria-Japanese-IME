#!/usr/bin/env python3
"""「AI モデル」の 高精度 / 軽量 を、動いているまま切り替えて測る(docs/adr/0119)。

製品と同じ session_handler を別のプロセスで動かし、設定画面と同じ順(設定を保存 → 読み直しを頼む)で切り替える。
切り替わるまでの時間、GPU の専用メモリ、切り替えた後の最初の変換の時間、文ごとの答えを出す。

    python -X utf8 mozc/tools/ai_model_switch.py <session_handler_main.exe> --data <組.json> [--n 12] [--dll <asteria_engine.dll>]
"""
import argparse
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

import eval_ai
from session_eval import to_romaji


class Handler:
    def __init__(self, exe, models, env):
        self.dir = tempfile.TemporaryDirectory(prefix="asteria-ai-model-", ignore_cleanup_errors=True)
        self.profile = Path(self.dir.name) / "session"
        self.lines = queue.Queue()
        self.p = subprocess.Popen([str(exe), "--dictionary=oss", "--profile=" + str(self.profile)],
                                  cwd=str(exe) + ".runfiles/_main", env=env, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.p.stdout:
            self.lines.put(line.decode("utf-8", "replace").rstrip())
        self.lines.put(None)

    def send(self, command):
        self.p.stdin.write((command + "\nSHOW_OUTPUT\n").encode("utf-8"))
        self.p.stdin.flush()
        out, tail = [], False
        while True:
            line = self.lines.get(timeout=60)
            if line is None:
                raise RuntimeError("終了した: " + "\n".join(out[-10:]))
            out.append(line)
            if tail and line.strip() == "}":
                return "\n".join(out)
            tail |= line.startswith("removed_candidate_words_for_debug {")

    def status(self):
        try:
            text = (self.profile / "kotori_ai_status.txt").read_text(encoding="utf-8", errors="replace")
        except OSError:
            return {}
        return dict(line.split("=", 1) for line in text.splitlines() if "=" in line)

    def wait(self, ready, limit=60):
        started = time.monotonic()
        while time.monotonic() - started < limit:
            if ready(self.status()):
                return time.monotonic() - started
            time.sleep(.05)
        raise RuntimeError(f"切り替わらない: {self.status()}")

    def gpu_memory(self):
        """このプロセスが使う GPU の専用メモリ(MB)。"""
        counter = f"\\GPU Process Memory(pid_{self.p.pid}_*)\\Dedicated Usage"
        done = subprocess.run(["powershell", "-NoProfile", "-Command",
                               f"((Get-Counter '{counter}' -ErrorAction SilentlyContinue).CounterSamples | "
                               "Measure-Object CookedValue -Sum).Sum"], capture_output=True, text=True)
        return round(float(done.stdout.strip() or 0) / 2**20)

    def convert(self, romaji):
        delay = lambda text: (m := re.search(r"delay_millisec: (\d+)", text)) and int(m.group(1))
        for key in romaji:
            self.send("SEND_KEY\t" + key)
            time.sleep(.015)
        time.sleep(.15)
        started = time.monotonic()
        text = self.send("SEND_KEY\tSpace")
        while (wait := delay(text)) is not None and time.monotonic() - started < 10:
            time.sleep(wait / 1000)
            text = self.send("KOTORI_REFRESH")
        ms = (time.monotonic() - started) * 1000
        body = re.split(r"\n\w+ \{", text.split("preedit {", 1)[1], maxsplit=1)[0] if "preedit {" in text else ""
        self.send("SEND_KEY\tESC")
        self.send("SEND_KEY\tESC")
        return "".join(re.findall(r'^\s+value: "([^"\n]*)"', body, re.M)), ms

    def close(self):
        self.p.stdin.close()
        self.p.wait(timeout=60)
        self.dir.cleanup()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exe", type=Path)
    ap.add_argument("--data", required=True)
    ap.add_argument("--models", default=eval_ai.default_models())
    ap.add_argument("--dll", help="試す asteria_engine.dll")
    ap.add_argument("--n", type=int, default=12)
    args = ap.parse_args()
    items = json.load(open(args.data, encoding="utf-8"))[: args.n]
    keys = [k for k in (it.get("romaji") or to_romaji(it["input"]) for it in items) if k]
    env = dict(os.environ, KOTORI_MODEL_DIR=args.models, KOTORI_RUNTIME_DIR=args.models)
    if args.dll:
        env["ASTERIA_ENGINE_DLL"] = str(Path(args.dll).resolve())
    exe = args.exe.resolve()

    def run(handler, title):
        got = [handler.convert(k) for k in keys]
        times = sorted(ms for _, ms in got)
        print(f"{title}: 機器 {handler.status().get('device')}  GPU {handler.gpu_memory()} MB  "
              f"最初の変換 {got[0][1]:.0f} ms  中央値 {times[len(times) // 2]:.0f} ms", flush=True)
        return [text for text, _ in got]

    # くらべるもの: はじめから GPU を使わずに起動したとき。
    handler = Handler(exe, args.models, dict(env, KOTORI_LM_DEVICE="cpu", CUDA_VISIBLE_DEVICES="-1"))
    handler.send("SEND_KEY\tON\nSEND_KEYS\tai\nSEND_KEY\tESC")
    handler.wait(lambda s: s.get("device") == "CPU" and s.get("state") not in ("loading", "unknown", None))
    cpu = run(handler, "GPU のない PC と同じ起動")
    handler.close()

    handler = Handler(exe, args.models, env)
    handler.send("SEND_KEY\tON\nSEND_KEYS\tai\nSEND_KEY\tESC")
    handler.wait(lambda s: s.get("state") == "llm")
    first = run(handler, "高精度(はじめ)")
    results = {}
    for name, value in (("軽量", "ASTERIA_AI_LIGHT"), ("高精度(戻した後)", "ASTERIA_AI_ACCURATE"),
                        ("軽量(2 回目)", "ASTERIA_AI_LIGHT")):
        light = value.endswith("LIGHT")
        handler.send(f"SET_CONFIG\tasteria_ai_model\t{value}")
        handler.send("RELOAD")
        took = handler.wait(lambda s: (s.get("device") == "CPU") == light and
                            (light and s.get("state") not in ("loading", "unknown", None) or s.get("state") == "llm"))
        print(f"  → {name}: 切り替わるまで {took:.2f} 秒")
        results[name] = run(handler, name)
    handler.close()

    same = lambda a, b: f"{sum(x == y for x, y in zip(a, b))}/{len(a)}"
    print(f"軽量の答えが、GPU のない PC と同じ: {same(results['軽量'], cpu)}")
    print(f"戻した後の答えが、はじめの高精度と同じ: {same(results['高精度(戻した後)'], first)}")
    for x, y in zip(results["軽量"], cpu):
        if x != y:
            print(f"  違い: {x} / {y}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
