"""使い捨ての枝だけの道具。Edge を新しいプロファイルで何度も開き、手元のページが開くまでの時間と、開かなかった回数を数える。"""
import ctypes
import json
import msvcrt
import os
import subprocess
import sys
import time
from pathlib import Path

import app_matrix as m

group, out, msi, times = sys.argv[1], Path(sys.argv[2]).resolve(), [Path(p).resolve() for p in sys.argv[4:]], int(sys.argv[3])
assert m.disposable()
os.environ["ASTERIA_DISPOSABLE_WINDOWS"] = "1"
(out / "dumps").mkdir(parents=True, exist_ok=True)
if msi:
    m.prepare(msi, out)
desk = m.Desk()
other = m.APPS["notepad"](desk, out, "notepad", 380)
other.start()
if msi:
    m.ime_ready(other)


def dump(pid, path):
    k, h = ctypes.WinDLL("kernel32"), ctypes.WinDLL("dbghelp")
    k.OpenProcess.restype = ctypes.c_void_p
    process = k.OpenProcess(0x1F0FFF, False, int(pid))
    if process:
        with open(path, "wb") as f:
            h.MiniDumpWriteDump(ctypes.c_void_p(process), int(pid), ctypes.c_void_p(msvcrt.get_osfhandle(f.fileno())), 0, None, None, None)


rows = []
for i in range(times):
    a = m.APPS["edge"](desk, out, "edge", 0)
    began, late = time.monotonic(), None
    try:
        m.App.start(a)
        ok, why = True, ""
    except m.Failed as e:
        ok, why = False, str(e)
        m.shot(out / f"{group}-{i}.png")
        port = a.server.server_port
        titles = [(h, desk.cls(h), desk.text(h), desk.pid(h)) for h in desk.windows() if desk.u.IsWindowVisible(h) and desk.cls(h) == "Chrome_WidgetWin_1"]
        net = [x for x in subprocess.run(["netstat", "-ano"], capture_output=True, text=True).stdout.splitlines() if f":{port} " in x]
        procs = subprocess.run(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | ForEach-Object { '{0} {1} {2}' -f $_.ProcessId, $_.ParentProcessId, $_.CommandLine.Substring(0, [Math]::Min(230, $_.CommandLine.Length)) }"], capture_output=True, text=True).stdout
        (out / f"{group}-{i}.txt").write_text(json.dumps(dict(titles=titles, net=net, asked=a.asked, state=a.state), ensure_ascii=False, indent=1) + "\n" + procs, encoding="utf-8")
        for _, _, _, pid in titles[:1]:
            dump(pid, out / "dumps" / f"{group}-{i}.dmp")
        late = m.wait(lambda: next((h for h in desk.windows() if a.marker in desk.text(h)), None), 60, 0.5) and round(time.monotonic() - began, 1)
    rows.append(dict(i=i, ok=ok, seconds=round(time.monotonic() - began, 1), asked=a.asked, late=late, why=why))
    print(f"RESULT {group} {json.dumps(rows[-1], ensure_ascii=False)}", flush=True)
    a.close()
    subprocess.run(["taskkill", "/F", "/IM", "msedge.exe"], capture_output=True)
    time.sleep(1)
(out / "rows.json").write_text(json.dumps(rows, ensure_ascii=False), encoding="utf-8")
