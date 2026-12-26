"""アプリを開いたまま新しい版を上から入れ、そのアプリで打ち続けられるかを見る。

  python mozc/tools/upgrade_open_apps.py --old AsteriaModels64.msi old.msi --new new.msi --during type:chrome --after notepad,chrome,edge --out out

--during は、入れ替えの間にすること:
  idle          何もしない
  type:<アプリ>  そのアプリで打ち続ける
  switch        窓を行き来する(打たない)

--new を付けなければ、--old の最後の MSI の版だけを上げたものを入れる。アプリが読み込んでいるのは --old の部品なので、
その版の部品が、自分の更新に耐えるかを見るときに使う。

キーを送るので、使い捨ての Windows(GitHub Actions・Windows Sandbox)でだけ動く。
結果: <out>/upgrade.json。どれかのアプリで打てなければ、終了コード 3。
"""
import argparse
import base64
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

import psutil

import app_matrix as m

OURS = ("mozc_server.exe", "mozc_renderer.exe", "mozc_tool.exe", "mozc_broker.exe")


class Watch(threading.Thread):
    """Asteria のプログラムがいつ、どのアプリから始まり、いつ終わったか。"""

    def __init__(self, zero):
        super().__init__(daemon=True)
        self.zero, self.events, self.alive, self.names = zero, [], {}, {}

    def run(self):
        while True:
            now = {}
            for p in psutil.process_iter(["pid", "ppid", "name"]):
                i = p.info
                self.names.setdefault(i["pid"], i["name"])
                if (i["name"] or "").lower() in OURS:
                    now[i["pid"]] = i
            at = round(time.monotonic() - self.zero(), 2)
            for pid in now.keys() - self.alive.keys():
                try:
                    args = " ".join(psutil.Process(pid).cmdline()[1:])
                except psutil.Error:
                    args = "?"
                parent = now[pid]["ppid"]
                self.events.append([at, "start", now[pid]["name"], pid, f"by {self.names.get(parent)}({parent})", args])
            for pid in self.alive.keys() - now.keys():
                self.events.append([at, "end", self.alive[pid]["name"], pid])
            self.alive = now
            time.sleep(0.03)


# 版を上げ、製品とパッケージの番号を新しくする。前の版として消してよい版(Upgrade 表)は、元の版までのままで足りる。
RAISE = r"""
$ErrorActionPreference = 'Stop'
$installer = New-Object -ComObject WindowsInstaller.Installer
function Invoke-Member($o, $name, $kind, $values) { $o.GetType().InvokeMember($name, $kind, $null, $o, $values) }
$db = Invoke-Member $installer 'OpenDatabase' 'InvokeMethod' @($env:MSI, 1)
function Read-One($sql) {
  $view = Invoke-Member $db 'OpenView' 'InvokeMethod' @($sql); [void](Invoke-Member $view 'Execute' 'InvokeMethod' $null)
  $row = Invoke-Member $view 'Fetch' 'InvokeMethod' $null; Invoke-Member $row 'StringData' 'GetProperty' @(1)
}
function Set-Rows($sql) {
  $view = Invoke-Member $db 'OpenView' 'InvokeMethod' @($sql); [void](Invoke-Member $view 'Execute' 'InvokeMethod' $null)
  [void](Invoke-Member $view 'Close' 'InvokeMethod' $null)
}
$old = Read-One "SELECT ``Value`` FROM ``Property`` WHERE ``Property``='ProductVersion'"
$v = $old.Split('.'); $v[2] = [string]([int]$v[2] + 1); $new = $v -join '.'
Set-Rows "UPDATE ``Property`` SET ``Value``='$new' WHERE ``Property``='ProductVersion'"
Set-Rows "UPDATE ``Property`` SET ``Value``='$([guid]::NewGuid().ToString('B').ToUpper())' WHERE ``Property``='ProductCode'"
$info = Invoke-Member $db 'SummaryInformation' 'GetProperty' @(4)
[void](Invoke-Member $info 'Property' 'SetProperty' @(9, [guid]::NewGuid().ToString('B').ToUpper()))
[void](Invoke-Member $info 'Persist' 'InvokeMethod' $null)
[void](Invoke-Member $db 'Commit' 'InvokeMethod' $null)
"$old -> $new"
"""


def raise_version(msi, out):
    """版だけが新しい、同じ中身の MSI を作る。"""
    new = out / f"raised-{msi.name}"
    shutil.copyfile(msi, new)
    script = base64.b64encode(RAISE.encode("utf-16-le")).decode()  # そのまま渡すと、引用符が外れる
    print("版を上げた:", m.run(["powershell", "-NoProfile", "-EncodedCommand", script], env={**os.environ, "MSI": str(new)}).strip(), flush=True)
    return new


def close_dialogs(desk):
    """エラーの窓があれば、題と本文を残して閉じる(前に出たままだと、ほかのアプリで打てない)。"""
    shown = m.error_dialogs(desk)
    for h, _ in shown:
        desk.u.PostMessageW(h, 0x0010, 0, 0)  # WM_CLOSE
        time.sleep(0.5)
    return [text for _, text in shown]


def try_typing(a):
    """そのアプリで 1 語を変換する。3 回まで。入った文字と、かかった時間を残す。"""
    tries = []
    for _ in range(3):
        started = time.monotonic()
        try:
            close_dialogs(a.d)
            a.focus()
            a.clear()
            a.ime(True)
            want = m.convert(a)
            a.flush()
            m.wait(lambda: a.text() == want and not a.composing(), 6)
            tries.append({"ok": a.text() == want, "text": a.text()})
        except m.Failed as e:
            tries.append({"ok": False, "error": str(e)})
        tries[-1]["seconds"] = round(time.monotonic() - started, 1)
        if tries[-1]["ok"]:
            break
    return tries


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--old", type=Path, nargs="+", required=True)
    ap.add_argument("--new", type=Path)
    ap.add_argument("--during", required=True)
    ap.add_argument("--after", required=True, help="入れ替えの後に試す順。どれも、入れ替えの前から開いておく")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    if not m.disposable():
        raise SystemExit("キーを送るので、使い捨ての Windows(GitHub Actions・Windows Sandbox)でだけ動かす")
    os.environ["ASTERIA_DISPOSABLE_WINDOWS"] = "1"
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    new = args.new.resolve() if args.new else raise_version(args.old[-1].resolve(), out)
    zero = time.monotonic()
    watch = Watch(lambda: zero)
    m.prepare([p.resolve() for p in args.old], out)
    desk = m.Desk()
    apps = {}
    for i, name in enumerate(args.after.split(",")):
        apps[name] = m.APPS[name](desk, out, name, 60 * i)
        apps[name].start()
        m.ime_ready(apps[name])
    print("前の版で、どのアプリでも打てた", flush=True)
    watch.start()

    zero = time.monotonic()
    install = subprocess.Popen(["msiexec", "/i", str(new), "/qn", "/norestart", "/L*v", str(out / "install-new.log")])
    kind, _, target = args.during.partition(":")
    actions = 0
    if kind == "type":
        apps[target].focus()
        apps[target].ime(True)
    turn = list(apps.values())
    while install.poll() is None:
        if kind == "type":
            desk.type("a")
            actions += 1
            if actions % 8 == 0:
                desk.press("esc", gap=0.05)
            time.sleep(0.05)
        elif kind == "switch":
            desk.u.SetForegroundWindow(turn[actions % len(turn)].hwnd)
            actions += 1
            time.sleep(0.15)
        else:
            time.sleep(0.1)
    took = round(time.monotonic() - zero, 1)
    print(f"入れ替え {took} 秒、終了コード {install.returncode}、その間の操作 {actions} 回", flush=True)
    m.need(install.returncode in (0, 3010), "新しい版が入らない")
    time.sleep(2)
    m.shot(out / "after-install.png")

    result = {"during": args.during, "install_seconds": took, "actions": actions, "apps": {}, "dialogs": close_dialogs(desk)}
    for name, a in apps.items():
        result["apps"][name] = try_typing(a)
        m.shot(out / f"after-{name}.png")
        print(f"  {name}: {json.dumps(result['apps'][name], ensure_ascii=False)}", flush=True)
    # 打てなかったアプリも、開き直せば打てるか。
    for name in [n for n, t in result["apps"].items() if not t[-1]["ok"]]:
        apps[name].close()
        again = m.APPS[name](desk, out, name, 0)
        try:
            again.start()
            time.sleep(3)
            result["apps"][name + "(開き直した)"] = try_typing(again)
        except m.Failed as e:
            result["apps"][name + "(開き直した)"] = [{"ok": False, "error": str(e)}]
        m.shot(out / f"reopened-{name}.png")
        print(f"  {name} を開き直した: {json.dumps(result['apps'][name + '(開き直した)'], ensure_ascii=False)}", flush=True)
        again.close()
    result["dialogs"] += close_dialogs(desk)
    result["loaded"] = m.tasklist("/M", "mozc_tip64*")
    result["events"] = watch.events
    for e in watch.events:
        print("   ", *e, flush=True)
    (out / "upgrade.json").write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")
    bad = [n for n, t in result["apps"].items() if not t[-1]["ok"] and "(" not in n]
    line = f"| {args.during} | {args.after} | {'打てない: ' + '、'.join(bad) if bad else 'どのアプリでも打てた'} |\n"
    print(line)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("| 入れ替えの間 | 後で打った順 | 結果 |\n| --- | --- | --- |\n" + line)
    return m.OUT_OF_ORDER if bad else 0


if __name__ == "__main__":
    sys.exit(main())
