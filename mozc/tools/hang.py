"""使い捨ての枝だけの道具。打つ → Space → 候補を選ぶ → Enter を繰り返し、アプリが 1 秒以上返事をしない所を探して、その瞬間の中身を残す。"""
import ctypes
import json
import msvcrt
import os
import sys
import threading
import time
from pathlib import Path

import app_matrix as m

label, name, out, minutes, msi = sys.argv[1], sys.argv[2], Path(sys.argv[3]).resolve(), float(sys.argv[4]), [Path(p).resolve() for p in sys.argv[5:]]
assert m.disposable()
os.environ["ASTERIA_DISPOSABLE_WINDOWS"] = "1"
(out / "dumps").mkdir(parents=True, exist_ok=True)
m.prepare(msi, out)
if os.environ.get("MULTITYPE") == "true":
    m.turn_on_multitype()
desk = m.Desk()
k, dbg = ctypes.WinDLL("kernel32"), ctypes.WinDLL("dbghelp")
k.OpenProcess.restype = ctypes.c_void_p


def dump(pid, path):
    process = k.OpenProcess(0x1F0FFF, False, int(pid))
    if process:
        with open(path, "wb") as f:
            dbg.MiniDumpWriteDump(ctypes.c_void_p(process), int(pid), ctypes.c_void_p(msvcrt.get_osfhandle(f.fileno())), 0x1000, None, None, None)
        k.CloseHandle(ctypes.c_void_p(process))


a = m.APPS[name](desk, out, name, 0)
kind = "edit" if name == "notepad" else "notepad"
a.other = m.APPS[kind](desk, out, kind, 380)
a.other.start()
m.ime_ready(a.other)
a.start()
m.ime_ready(a)
step, hangs, stop = "", [], False


def watch():
    answer = ctypes.c_size_t()
    while not stop:
        began, at = time.monotonic(), step
        if not a.d.u.SendMessageTimeoutW(m.w.HWND(a.hwnd), 0, 0, 0, 0, 1000, ctypes.byref(answer)):
            n = len(hangs)
            hangs.append(dict(step=at, seconds=None, at=time.strftime("%H:%M:%S")))
            server = m.asteria_pids().get("mozc_server.exe", 0)
            if n < 6:
                for i in range(2):
                    dump(server, out / "dumps" / f"{label}-{n}-server{i}.dmp")
                    dump(desk.pid(a.hwnd), out / "dumps" / f"{label}-{n}-app{i}.dmp")
                    time.sleep(0.3)
            while not a.d.u.SendMessageTimeoutW(m.w.HWND(a.hwnd), 0, 0, 0, 0, 500, ctypes.byref(answer)) and not stop:
                pass
            hangs[n]["seconds"] = round(time.monotonic() - began, 1)
            print(f"HANG {label} {json.dumps(hangs[n], ensure_ascii=False)}", flush=True)
        time.sleep(0.1)


threading.Thread(target=watch, daemon=True).start()
end, loops, wrong = time.monotonic() + minutes * 60, 0, 0
words = [("tuginosiaideomeibannkaisitai", 2), ("tuginosiaideomeibannkaisitai", 1), ("asitanokaiginosiryouwookuttekudasai", 2), ("kyouhaiitennkidesune", 1)]
while time.monotonic() < end:
    for keys, spaces in words:
        try:
            step = f"{keys[:8]} clear"
            if loops % 4 == 0:
                a.focus()
                a.clear()
            step = f"{keys[:8]} type"
            a.d.type(keys)
            step = f"{keys[:8]} space"
            a.d.press("space", gap=(2.5, 12, 6)[loops % 3])
            if spaces == 2:
                step = f"{keys[:8]} space2"
                a.d.press("space", gap=1)
            step = f"{keys[:8]} enter"
            a.d.press("enter", gap=0.7)
            loops += 1
            if a.composing() or not a.settled():
                wrong += 1
        except m.Failed as e:
            print(f"FAILED {label} {step} {e}", flush=True)
            wrong += 1
stop = True
time.sleep(0.5)
print(f"RESULT {label} {json.dumps(dict(loops=loops, wrong=wrong, hangs=hangs), ensure_ascii=False)}", flush=True)
(out / "hang.json").write_text(json.dumps(dict(loops=loops, wrong=wrong, hangs=hangs), ensure_ascii=False), encoding="utf-8")
