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


class Node(ctypes.Structure):
    class U(ctypes.Union):
        class Lock(ctypes.Structure):
            _fields_ = [("name", ctypes.c_wchar * 128), ("timeout", ctypes.c_int64), ("alertable", m.w.BOOL)]

        class Thread(ctypes.Structure):
            _fields_ = [(n, m.w.DWORD) for n in ("pid", "tid", "wait", "switches")]
        _fields_ = [("lock", Lock), ("thread", Thread)]
    _fields_ = [("type", ctypes.c_int), ("status", ctypes.c_int), ("u", U)]


TYPES = " critsec sendmessage mutex alpc com threadwait procwait thread comactivation unknown socket smb".split(" ")
STATES = " noaccess running blocked pidonly pidonlyrpcss owned notowned abandoned unknown error".split(" ")
adv = ctypes.WinDLL("advapi32")
adv.OpenThreadWaitChainSession.restype = ctypes.c_void_p
session = adv.OpenThreadWaitChainSession(0, None)


def chain(tid):
    """このスレッドが誰を待っているか(Windows の Wait Chain Traversal)。"""
    count, cycle, nodes = m.w.DWORD(16), m.w.BOOL(), (Node * 16)()
    if not adv.GetThreadWaitChain(ctypes.c_void_p(session), None, 7, tid, ctypes.byref(count), nodes, ctypes.byref(cycle)):
        return f"error {k.GetLastError()}"
    return [f"{TYPES[n.type]}/{STATES[n.status]}" + (f" {n.u.thread.pid}:{n.u.thread.tid} wait={n.u.thread.wait}" if n.type == 8 else f" {n.u.lock.name}")
            for n in nodes[:min(count.value, 16)]] + (["CYCLE"] if cycle.value else [])


def threads():
    """すべてのプロセスのスレッドの、今の状態と待っている理由。"""
    size = 1 << 22
    b = ctypes.create_string_buffer(size)
    if ctypes.WinDLL("ntdll").NtQuerySystemInformation(5, b, size, None):
        return {}
    raw, at, got = b.raw, 0, {}
    import struct
    while True:
        step_, n = struct.unpack_from("<II", raw, at)
        length, _, ptr = struct.unpack_from("<HHxxxxQ", raw, at + 0x38)
        pid, = struct.unpack_from("<Q", raw, at + 0x50)
        image = ctypes.wstring_at(ptr, length // 2) if ptr else "idle"
        for i in range(n):
            o = at + 0x100 + 0x50 * i
            tid, = struct.unpack_from("<Q", raw, o + 0x30)
            switches, state, reason = struct.unpack_from("<III", raw, o + 0x40)
            got[pid, tid] = (image, state, reason, switches)
        if not step_:
            return got
        at += step_


class Info(ctypes.Structure):
    _fields_ = [("size", m.w.DWORD), ("flags", m.w.DWORD)] + [(n, m.w.HWND) for n in "active focus capture menu move caret".split()] + [("rect", m.w.RECT)]


def look(n):
    """固まっている間の様子。ほかの窓も止まっているか、誰が誰を待っているか、どのスレッドが動いていないか。"""
    u, answer, r = a.d.u, ctypes.c_size_t(), {}
    m.shot(out / f"{label}-{n}.png")
    tid = u.GetWindowThreadProcessId(m.w.HWND(a.hwnd), None)
    info = Info(size=ctypes.sizeof(Info))
    u.GetGUIThreadInfo(tid, ctypes.byref(info))
    r["app"] = dict(tid=tid, hwnd=a.hwnd, flags=info.flags, active=info.active, focus=info.focus, capture=info.capture, foreground=u.GetForegroundWindow(), chain=chain(tid))
    seen = {}
    for h in desk.windows():
        t = u.GetWindowThreadProcessId(m.w.HWND(h), None)
        if t in seen or not u.IsWindowVisible(h):
            continue
        began = time.monotonic()
        ok = u.SendMessageTimeoutW(m.w.HWND(h), 0, 0, 0, 0, 300, ctypes.byref(answer))
        seen[t] = dict(cls=desk.cls(h), pid=desk.pid(h), owner=u.GetWindow(m.w.HWND(h), 4), ok=bool(ok), ms=round((time.monotonic() - began) * 1000))
        if not ok:
            seen[t]["chain"] = chain(t)
    r["windows"] = seen
    one = threads()
    time.sleep(0.5)
    two = threads()
    want = ("notepad.exe", "mozc_renderer.exe", "mozc_server.exe", "ctfmon.exe", "textinputhost.exe", "apphosts.exe", "python.exe", "explorer.exe", "dwm.exe", "csrss.exe")
    r["threads"] = [(two[x][0], x[0], x[1], two[x][1], two[x][2], two[x][3] - one.get(x, (0, 0, 0, 0))[3]) for x in sorted(two) if two[x][0].lower() in want]
    r["chains"] = {f"{x[0]}:{x[1]}": chain(x[1]) for x in two if two[x][0].lower() in ("mozc_renderer.exe", "ctfmon.exe", "textinputhost.exe")}
    for x in {(two[x][0].lower(), x[0]) for x in two if two[x][0].lower() in ("mozc_renderer.exe", "ctfmon.exe", "textinputhost.exe", "python.exe")}:
        dump(x[1], out / "dumps" / f"{label}-{n}-{x[0][:-4]}-{x[1]}.dmp")
    (out / f"look-{label}-{n}.json").write_text(json.dumps(r, ensure_ascii=False, indent=1, default=str), encoding="utf-8")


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
                try:
                    look(n)
                except Exception as e:
                    print(f"LOOK {label} {e!r}", flush=True)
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
if label == "off":  # 比べるため。日本語入力をオフにして、同じ間合いでキーだけを送る(変換も候補の窓もない)
    a.ime(False)
elif label != "none":
    look(99)  # ふだんの様子。道具が動くことの確かめも兼ねる
while time.monotonic() < end:
    for keys, spaces in words:
        try:
            step = f"{keys[:8]} clear"
            if loops % 4 == 0:
                a.focus()
                a.clear()
                if label == "off":
                    a.ime(False)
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
            got = a.composing() or not a.settled()
            if got:
                wrong += 1
        except m.Failed as e:
            print(f"FAILED {label} {step} {e}", flush=True)
            wrong += 1
stop = True
time.sleep(0.5)
print(f"RESULT {label} {json.dumps(dict(loops=loops, wrong=wrong, hangs=hangs), ensure_ascii=False)}", flush=True)
(out / "hang.json").write_text(json.dumps(dict(loops=loops, wrong=wrong, hangs=hangs), ensure_ascii=False), encoding="utf-8")
