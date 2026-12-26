"""本物のアプリに日本語を打ち、文字の消失・二重入力・モードの取り違えがないかを表にする。

  python mozc/tools/app_matrix.py --msi Asteria64.msi --out app-matrix [--apps notepad,edge ...] [--cases ...]

キーとマウスを送るので、使い捨ての Windows(GitHub Actions のランナー、Windows Sandbox)でだけ動く。普段の PC では止まる。
変換の正解率は測らない(ab_suite.py の仕事)。アプリと IME の間で文字がこわれないことだけを見る。

結果: <out>/apps.json(操作ごとの合否と、外れたときの中身)、apps.md(表)、外れたときの画面 *.png。
"""
import argparse
import contextlib
import ctypes
import ctypes.wintypes as w
import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import asteria_paths  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
CLSID, PROFILE = "{2A1ADAE4-8061-4AC0-A7D4-713BF8DCB591}", "{455A87E7-275F-4582-92CB-6600917A436D}"
TIP = f"0411:{CLSID}{PROFILE}"
VK = dict(enter=0x0D, space=0x20, esc=0x1B, back=0x08, delete=0x2E, down=0x28, left=0x25, end=0x23, convert=0x1C, ime_on=0x16,
          ime_off=0x1A, kanji=0x19, ctrl=0x11, a=0x41, tab=0x09, f7=0x76, home=0x24, hiragana=0xF2, f2=0x71, f5=0x74)


def disposable():
    """使い捨ての Windows か。GitHub のランナーか、Windows Sandbox の中の決まった利用者。"""
    runner = os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("KOTORI_DISPOSABLE_RUNNER") == "github-hosted"
    return sys.platform == "win32" and (runner or os.environ.get("USERNAME") == "WDAGUtilityAccount")


class Failed(Exception):
    pass


class Skipped(Exception):
    """このアプリでは試せない操作。"""


def need(ok, message):
    if not ok:
        raise Failed(message)


def wait(cond, seconds=8.0, every=0.05):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        v = cond()
        if v:
            return v
        time.sleep(every)
    return cond()


# --- キー・マウス・窓 -------------------------------------------------------------------------

class _Key(ctypes.Structure):
    _fields_ = [("vk", w.WORD), ("scan", w.WORD), ("flags", w.DWORD), ("time", w.DWORD), ("extra", ctypes.c_size_t)]


class _Mouse(ctypes.Structure):
    _fields_ = [("dx", w.LONG), ("dy", w.LONG), ("data", w.DWORD), ("flags", w.DWORD), ("time", w.DWORD),
                ("extra", ctypes.c_size_t)]


class _Union(ctypes.Union):
    _fields_ = [("ki", _Key), ("mi", _Mouse)]


class _Input(ctypes.Structure):
    _fields_ = [("type", w.DWORD), ("u", _Union)]


class Desk:
    def __init__(self):
        self.u = u = ctypes.WinDLL("user32", use_last_error=True)
        for f, args, res in ((u.GetForegroundWindow, [], w.HWND), (u.IsWindowVisible, [w.HWND], w.BOOL),
                             (u.SetForegroundWindow, [w.HWND], w.BOOL), (u.GetWindowRect, [w.HWND, ctypes.c_void_p], w.BOOL),
                             (u.SendMessageTimeoutW, [w.HWND, w.UINT, ctypes.c_size_t, ctypes.c_void_p, w.UINT, w.UINT,
                                                      ctypes.POINTER(ctypes.c_size_t)], ctypes.c_ssize_t),
                             (u.MoveWindow, [w.HWND] + [ctypes.c_int] * 4 + [w.BOOL], w.BOOL),
                             (u.PostMessageW, [w.HWND, w.UINT, ctypes.c_size_t, ctypes.c_ssize_t], w.BOOL),
                             (u.GetClassNameW, [w.HWND, w.LPWSTR, ctypes.c_int], ctypes.c_int),
                             (u.GetWindowThreadProcessId, [w.HWND, ctypes.POINTER(w.DWORD)], w.DWORD)):
            f.argtypes, f.restype = args, res
        self.enum = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
        u.EnumWindows.argtypes = [self.enum, w.LPARAM]
        u.EnumChildWindows.argtypes = [w.HWND, self.enum, w.LPARAM]
        u.SetProcessDPIAware()
        u.SystemParametersInfoW(0x2001, 0, None, 0)  # SPI_SETFOREGROUNDLOCKTIMEOUT: 前面の窓を替えるのを待たせない

    def send(self, *inputs):
        a = (_Input * len(inputs))(*inputs)
        need(self.u.SendInput(len(inputs), a, ctypes.sizeof(_Input)) == len(inputs),
             f"SendInput が通らない({ctypes.get_last_error()})")

    def key(self, vk, up):
        k = _Input(type=1)
        k.u.ki = _Key(vk, self.u.MapVirtualKeyW(vk, 0), 2 if up else 0, 0, 0)
        return k

    def press(self, name, *hold, gap=0.12):
        vks = [VK[h] for h in hold] + [VK[name]]
        self.send(*[self.key(v, False) for v in vks], *[self.key(v, True) for v in reversed(vks)])
        time.sleep(gap)

    def type(self, text, gap=0.015):
        for ch in text:
            vk = self.u.VkKeyScanW(ord(ch))
            need(0 <= vk < 0x100, f"打てない文字: {ch}")
            self.send(self.key(vk, False), self.key(vk, True))
            if gap:
                time.sleep(gap)

    def click(self, x, y):
        self.u.SetCursorPos(x, y)
        time.sleep(0.08)
        down, up = _Input(type=0), _Input(type=0)
        down.u.mi, up.u.mi = _Mouse(0, 0, 0, 2, 0, 0), _Mouse(0, 0, 0, 4, 0, 0)
        self.send(down, up)
        time.sleep(0.15)

    def windows(self, parent=None):
        found = []
        cb = self.enum(lambda h, _: found.append(h) or True)
        self.u.EnumChildWindows(parent, cb, 0) if parent else self.u.EnumWindows(cb, 0)
        return found

    def cls(self, h):
        b = ctypes.create_unicode_buffer(256)
        self.u.GetClassNameW(h, b, 256)
        return b.value

    def text(self, h):
        """窓の文字(WM_GETTEXT)。止まっている窓は待たない。"""
        b, got = ctypes.create_unicode_buffer(16384), ctypes.c_size_t()
        self.u.SendMessageTimeoutW(h, 0x0D, 16384, ctypes.cast(b, ctypes.c_void_p), 2, 2000, ctypes.byref(got))
        return b.value

    def rect(self, h):
        r = w.RECT()
        self.u.GetWindowRect(h, ctypes.byref(r))
        return r.left, r.top, r.right, r.bottom

    def pid(self, h):
        p = w.DWORD()
        self.u.GetWindowThreadProcessId(h, ctypes.byref(p))
        return p.value

    def shown(self, name):
        return next((h for h in self.windows() if self.cls(h) == name and self.u.IsWindowVisible(h)), None)

    def candidates(self):
        return self.shown("KotoriCandidateWindow")


# --- 入力先のアプリ ---------------------------------------------------------------------------

def error_dialogs(desk):
    """Asteria のエラーの窓(変換サーバーの返事が読めないときなどに出る)の題と本文。"""
    out = []
    for h in desk.windows():
        title = desk.text(h)
        if desk.u.IsWindowVisible(h) and "Asteria" in title and "Error" in title:
            body = " ".join(filter(None, (desk.text(c) for c in desk.windows(h))))
            out.append((h, f"{title}: {body}"))
    return out


class App:
    """入力先。開き方と、中の文字の読み方だけがアプリごとに違う。"""
    off_key = "ime_off"
    skip = ()  # このアプリでは意味のない操作

    def __init__(self, desk, out, name, top):
        self.d, self.out, self.name, self.top = desk, out, name, top
        self.marker = f"asteria-{name}-{int(time.time() * 1000) % 10**8}"
        self.proc = self.hwnd = None

    def launch(self):
        raise NotImplementedError

    def text(self):
        raise NotImplementedError

    def composing(self):
        """まだ確定していない文字があるか。分からないアプリでは False。"""
        return False

    def ime(self, on):
        self.d.press("ime_on" if on else "ime_off", gap=0.4)

    def flush(self):
        """中身を外から読めるようにする(コンソールは Enter で行を渡すまで読めない)。"""

    def lines(self):
        return [line for line in self.text().split("\n") if line]

    def settled(self, seconds=0.6):
        """文字が seconds 秒変わらなくなってから読む。"""
        last, since = self.text(), time.monotonic()
        end = since + 6
        while time.monotonic() < end and (time.monotonic() - since < seconds or self.composing()):
            time.sleep(0.05)
            if self.text() != last:
                last, since = self.text(), time.monotonic()
        return last

    def start(self):
        self.launch()
        self.hwnd = wait(lambda: next((h for h in self.d.windows() if self.d.u.IsWindowVisible(h)
                                       and self.marker in self.d.text(h)), None), 60, 0.2)
        need(self.hwnd, "窓が出ない")
        self.d.u.MoveWindow(self.hwnd, 0, self.top, 720, 370, True)
        time.sleep(1)
        self.focus()

    def spot(self):
        """入力欄の中の、文字のない所。"""
        left, top, right, bottom = self.d.rect(self.hwnd)
        return (left + right) // 2, top + (bottom - top) * 3 // 4

    def focus(self):
        self.d.u.SetForegroundWindow(self.hwnd)
        time.sleep(0.2)
        self.d.click(*self.spot())
        need(wait(lambda: self.d.u.GetForegroundWindow() == self.hwnd, 3), "窓が前面にならない")

    def clear(self):
        """欄を空にする。キーは前面の窓に届くので、先に focus() しておく。"""
        need(self.d.u.GetForegroundWindow() == self.hwnd, f"前面にない窓を空にしようとした: {self.name}")
        for _ in range(3):
            self.d.press("esc")
        self.d.press("a", "ctrl")
        self.d.press("delete")
        need(wait(lambda: self.text() == "", 4), f"欄を空にできない: {self.text()!r}")

    def close(self):
        if self.proc:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(self.proc.pid)], capture_output=True)


class Notepad(App):
    def launch(self):
        f = Path(tempfile.mkdtemp()) / f"{self.marker}.txt"
        f.write_text("", encoding="utf-8")
        self.proc = subprocess.Popen(["notepad.exe", str(f)])

    def text(self):
        for h in self.d.windows(self.hwnd):
            if self.d.cls(h) in ("Edit", "RichEditD2DPT"):
                return self.d.text(h).replace("\r\n", "\n").replace("\r", "\n")
        raise Failed("メモ帳の入力欄が見つからない")


class Host(App):
    """AppHosts.exe の窓(WPF・EDIT・RichEdit)。題に中身が出る。"""

    def launch(self):
        self.proc = subprocess.Popen([str(self.out / "AppHosts.exe"), self.name, self.marker])

    def text(self):
        return self.d.text(self.hwnd).partition("|")[2].replace("\r\n", "\n")


class Wpf(Host):
    off_key = "kanji"

    def ime(self, on):
        # WPF は VK_IME_ON・VK_IME_OFF を知らず、IME に渡さない。日本語キーボードのキーで切り替える。
        self.d.press("hiragana" if on else "kanji", gap=0.4)


class Console(App):
    """コマンドの窓。1 行ずつ読むプログラムを動かし、受け取った行を見る。"""
    skip = ("click_while_typing", "reconvert", "reconvert_cancel", "reconvert_sentence", "pick_with_mouse", "long_sentence",
            "tab_prediction", "mode_per_app", "edit_after_commit")

    def launch(self):
        self.file = Path(tempfile.mkdtemp()) / "lines.txt"
        self.file.write_text("", encoding="utf-8")
        self.base = 0
        self.proc = subprocess.Popen(["conhost.exe", str(self.out / "ConsoleHost.exe"), "console", self.marker, str(self.file)])

    def flush(self):
        self.d.press("enter", gap=0.3)

    def text(self):
        return self.file.read_text(encoding="utf-8").replace("\n", "")[self.base:]

    def lines(self):
        seen, out = 0, []
        for line in self.file.read_text(encoding="utf-8").split("\n"):
            if line and seen >= self.base:
                out.append(line)
            seen += len(line)
        return out

    def clear(self):
        for _ in range(3):
            self.d.press("esc")
        self.flush()
        self.base += len(self.text())


class VSCode(App):
    """VS Code。すぐに保存する設定にして、ファイルの中身を見る。"""

    def launch(self):
        exe = os.environ.get("VSCODE_EXE", "")
        need(Path(exe).is_file(), "VS Code がない(VSCODE_EXE)")
        home = Path(tempfile.mkdtemp())
        (home / "User").mkdir()
        (home / "User" / "settings.json").write_text(json.dumps({
            "files.autoSave": "afterDelay", "files.autoSaveDelay": 50, "workbench.startupEditor": "none", "update.mode": "none",
            "telemetry.telemetryLevel": "off", "editor.quickSuggestions": False, "editor.wordBasedSuggestions": "off",
            "editor.minimap.enabled": False, "security.workspace.trust.enabled": False, "chat.disableAIFeatures": True,
            "workbench.secondarySideBar.defaultVisibility": "hidden", "extensions.ignoreRecommendations": True}), encoding="utf-8")
        self.file = home / f"{self.marker}.txt"
        self.file.write_text("", encoding="utf-8")
        self.proc = subprocess.Popen([exe, "--user-data-dir", str(home), "--extensions-dir", str(home / "ext"), "--skip-welcome",
                                      "--skip-release-notes", "--disable-gpu", "-n", str(self.file)])

    def text(self):
        return self.file.read_text(encoding="utf-8").replace("\r\n", "\n")


PAGE = """<!doctype html><meta charset=utf-8><title>MARKER</title>
<style>body{margin:0}.f{box-sizing:border-box;width:100vw;height:100vh;font:24px sans-serif;border:0;outline:0}</style>
FIELD<script>
const f=document.querySelector('.f');let seq=0,log=[],composing=false;f.focus();
const value=()=>f.value!==undefined?f.value:f.innerText.replace(/\\n$/,'').replace(/\\u00a0/g,' ');
function send(){fetch('/state',{method:'POST',body:JSON.stringify({seq:++seq,value:value(),composing,log:log.slice(-60)})}).catch(()=>{})}
for(const n of ['compositionstart','compositionupdate','compositionend','input','click','dblclick'])f.addEventListener(n,e=>{
 if(e.type=='compositionstart')composing=true;if(e.type=='compositionend')composing=false;
 log.push([e.type,e.data,e.inputType,value()]);send()});
send();
</script>"""


class Web(App):
    """ブラウザー。ページが中身とイベントを手元のサーバーに送るので、読むために触らない。"""
    paths = []
    field = "<textarea class=f></textarea>"

    def options(self, profile):
        return [f"--user-data-dir={profile}", "--no-first-run", "--no-default-browser-check", "--disable-sync"]

    def launch(self):
        exe = next((p for p in self.paths if Path(p).is_file()), None)
        need(exe, "このブラウザーが入っていない")
        self.state = {"seq": 0, "value": "", "log": []}
        app = self
        page = PAGE.replace("MARKER", self.marker).replace("FIELD", self.field).encode()

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.end_headers()
                self.wfile.write(page)

            def do_POST(self):
                s = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                if s["seq"] > app.state["seq"]:
                    app.state = s
                self.send_response(204)
                self.end_headers()

            def log_message(self, *_):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.proc = subprocess.Popen([exe, *self.options(tempfile.mkdtemp()), f"http://127.0.0.1:{self.server.server_port}/"])

    def text(self):
        return self.state["value"]

    def composing(self):
        return self.state.get("composing", False)

    def close(self):
        super().close()
        if self.proc:
            self.server.shutdown()


class Edge(Web):
    paths = [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
             r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"]


class EdgeEditable(Edge):
    field = "<div class=f contenteditable></div>"


class Chrome(Web):
    paths = [r"C:\Program Files\Google\Chrome\Application\chrome.exe"]


class Firefox(Web):
    paths = [r"C:\Program Files\Mozilla Firefox\firefox.exe"]

    def options(self, profile):
        # 初回の案内(利用規約)が入力欄を隠すので、試験用のプロファイルでは出さない。
        prefs = {"browser.aboutwelcome.enabled": False, "browser.preonboarding.enabled": False,
                 "termsofuse.bypassNotification": True, "browser.shell.checkDefaultBrowser": False,
                 "datareporting.policy.dataSubmissionPolicyBypassNotification": True}
        (Path(profile) / "user.js").write_text("".join(f"user_pref({json.dumps(k)}, {json.dumps(v)});\n" for k, v in prefs.items()))
        return ["-no-remote", "-profile", profile]


# --- 操作 -------------------------------------------------------------------------------------
# どの操作も「最後に欄へ入っているべき文字」を返す。違えば外れ。

def convert(a):
    """打つ → Space → Enter"""
    a.d.type("nihonngo")
    a.d.press("space", gap=0.6)
    a.d.press("enter")
    return "日本語"


def at_once(a):
    """間を空けずに「打つ → Space → Enter」を 5 回"""
    for _ in range(5):
        a.d.type("toukyou", gap=0.004)
        a.d.press("space", gap=0)
        a.d.press("enter", gap=0)
    return "東京" * 5


# 前に変換した読みは待たずに出るので、毎回ちがう言葉を使う。
PLACES = [w.split(":") for w in (
    "oosaka:大阪 kyouto:京都 nagoya:名古屋 yokohama:横浜 sapporo:札幌 fukuoka:福岡 hiroshima:広島 sendai:仙台 nagasaki:長崎 "
    "koube:神戸 kumamoto:熊本 okinawa:沖縄 niigata:新潟 shizuoka:静岡 aomori:青森 kagoshima:鹿児島 okayama:岡山 "
    "tottori:鳥取 ehime:愛媛 toyama:富山 fukushima:福島 yamagata:山形 miyazaki:宮崎 kagawa:香川").split()]


KANA = dict(zip("a i u e o ka ki ku ke ko sa shi su se so ta chi tsu te to na ni nu ne no ha hi fu he ho ma mi mu me mo "
                "ya yu yo ra ri ru re ro wa ga gi gu ge go za ji zu ze zo da de do ba bi bu be bo n".split(),
                "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわがぎぐげござじずぜぞだでどばびぶべぼん"))
KANA.update(kyo="きょ", ppo="っぽ", tto="っと")


def to_kana(keys):
    out = ""
    while keys:
        n = next(n for n in (3, 2, 1) if keys[:n] in KANA)
        out, keys = out + KANA[keys[:n]], keys[n:]
    return out


def next_places(a, n):
    a.words = getattr(a, "words", [])
    if len(a.words) < n:
        a.words = list(PLACES)
    words, a.words = a.words[:n], a.words[n:]
    return words


def commit_then_newline(a, gap):
    """「Space → Enter(確定) → Enter(改行)」を 4 つの言葉で。Enter が消えると、行がつながる。"""
    words = next_places(a, 4)
    for keys, _ in words:
        a.d.type(keys, gap=0.004)
        for key in ("space", "enter", "enter"):
            a.d.press(key, gap=gap)
    a.d.type("kana")
    a.d.press("enter")
    a.flush()
    want = [w for _, w in words] + ["かな"]
    wait(lambda: a.lines() == want, 5)
    need(a.lines() == want, f"期待 {want} / 実際 {a.lines()}")
    return a.settled()


def enter_twice(a):
    """確定してすぐ、もう 1 回 Enter(改行・送信)。間を空けない"""
    return commit_then_newline(a, 0)


def enter_twice_by_hand(a):
    """確定してすぐ、もう 1 回 Enter(改行・送信)。速い人の手の間(80 ms)"""
    return commit_then_newline(a, 0.08)


def off_at_once(a):
    """確定してすぐ日本語入力を切り、英字を打つ"""
    ((keys, word),) = next_places(a, 1)
    a.d.type(keys, gap=0.004)
    for key in ("space", "enter", a.off_key):
        a.d.press(key, gap=0)
    a.d.type("abc", gap=0.03)
    return word + "abc"


def switched_off_at_once(a):
    """確定してすぐ、Windows が日本語入力を直接切るキー(Alt+半角/全角)で切り、英字を打つ"""
    ((keys, word),) = next_places(a, 1)
    a.d.type(keys, gap=0.004)
    for key in ("space", "enter", "kanji"):
        a.d.press(key, gap=0)
    a.d.type("abc", gap=0.03)
    return word + "abc"


def switched_off_while_typing(a):
    """打っている途中で、同じキーで切り、英字を打つ"""
    a.d.type("kana", gap=0.03)
    a.d.press("kanji", gap=0)
    a.d.type("abc", gap=0.03)
    return "かなabc"


def type_on_at_once(a):
    """Space のすぐ後に、Enter を押さず次の文字を打つ(変換を確定してから入る)"""
    want = ""
    for gap in (0, 0.08):
        ((keys, word),) = next_places(a, 1)
        a.d.type(keys, gap=0.004)
        a.d.press("space", gap=gap)
        a.d.type("ni", gap=gap or 0.004)
        a.d.press("enter", gap=0.5)
        want += word + "に"
    return want


def space_twice(a):
    """Space を続けて 2 回(2 番目の候補になる)"""
    ((keys, word),) = next_places(a, 1)
    a.d.type(keys, gap=0.004)
    for key in ("space", "space", "enter"):
        a.d.press(key, gap=0.08)
    a.flush()
    wait(lambda: a.text().strip(), 4)
    got = a.settled()
    need(got.strip() and got.strip() != word, f"1 番目のまま: {got!r}")
    need(got.strip() != to_kana(keys), f"変換されていない: {got!r}")
    return got


def cancel_at_once(a):
    """Space のすぐ後に Esc(読みに戻る。打った文字は消えない)"""
    want = ""
    for gap in (0.6, 0):  # ゆっくり押したときと、すぐ押したときが同じ
        ((keys, _),) = next_places(a, 1)
        a.d.type(keys, gap=0.004)
        a.d.press("space", gap=gap)
        a.d.press("esc", gap=0.3)
        a.d.press("enter", gap=0.3)
        want += to_kana(keys)
    return want


def edit_after_commit(a):
    """確定してすぐ、左矢印 → 次の言葉(1 つ前に入る)"""
    ((keys, word),) = next_places(a, 1)
    a.d.type(keys, gap=0.004)
    for key in ("space", "enter", "left"):
        a.d.press(key, gap=0)
    # 地名の間に別の地名を入れると、前後の文に引かれて変換の結果が変わる。見たいのは順番なので、変換しない。
    a.d.type("kana", gap=0.004)
    a.d.press("enter", gap=0)
    return word[:-1] + "かな" + word[-1]


def fast_typing(a):
    """速く打って、変換せずに確定を 3 回"""
    for _ in range(3):
        a.d.type("kyouhaiitennkidesukaratookuniikou", gap=0.004)
        a.d.press("enter", gap=0)
    return "きょうはいいてんきですからとおくにいこう" * 3


def go_on_typing(a):
    """変換した後、Enter を押さずに続けて打つ"""
    a.d.type("toukyou")
    a.d.press("space", gap=0.5)
    a.d.type("ni")
    a.d.press("enter")
    return "東京に"


def backspace(a):
    """途中を消して打ち直す"""
    a.d.type("kanaka")
    a.d.press("back")
    a.d.press("back")
    a.d.type("na")
    a.d.press("enter")
    return "かな"


def cancel(a):
    """変換を Esc で取り消してから、打ち直す"""
    a.d.type("toukyou")
    a.d.press("space", gap=0.5)
    for _ in range(3):
        a.d.press("esc")
    need(wait(lambda: a.text() == "", 3), f"取り消した文字が残った: {a.text()!r}")
    return convert(a)


def one_word(a):
    """「はし」の候補が 1 つだけ入っているか。二重に入れば、同じ文字の繰り返しか、長すぎる文字になる。"""
    wait(lambda: a.text().strip(), 4)
    got = a.settled()
    t = got.rstrip("\n")
    need(0 < len(t) <= 3 and t[: len(t) // 2] * 2 != t, f"1 語だけ入るはず: {got!r}")
    return got


def pick_with_keys(a):
    """候補を 2 つ下へ動かして確定"""
    a.d.type("hashi")
    a.d.press("space", gap=0.5)
    a.d.press("down", gap=0.3)
    a.d.press("down", gap=0.3)
    a.d.press("enter")
    a.flush()
    return one_word(a)


def pick_with_mouse(a):
    """候補の 2 行目をクリック"""
    a.d.type("hashi")
    a.d.press("space", gap=0.5)
    a.d.press("down", gap=0.4)
    h = wait(a.d.candidates, 5)
    need(h, "候補の窓が出ない")
    left, top, _, _ = a.d.rect(h)
    a.d.click(left + 40, top + 40)
    time.sleep(0.5)
    a.d.press("enter")  # クリックで確定していれば、ただの改行になる
    return one_word(a)


def leave_and_return(a):
    """打っている途中で別の窓へ移り、戻る"""
    a.d.type("nihonngo")
    time.sleep(0.4)
    a.other.focus()
    time.sleep(0.6)
    need(a.other.text() == "", f"別の窓に文字が入った: {a.other.text()!r}")
    a.focus()
    time.sleep(0.4)
    a.d.press("enter")
    wait(lambda: a.text().rstrip("\n") == "にほんご", 3)
    # 移った時に確定していれば、戻ってからの Enter は改行になる。どちらも正しい。
    return "にほんご\n" if a.text().endswith("\n") else "にほんご"


def click_while_typing(a):
    """打っている途中で、同じ欄の別の場所をクリックする"""
    a.d.type("aiu")
    a.d.press("enter")
    a.d.type("kana")
    time.sleep(0.4)
    a.d.click(*a.spot())
    time.sleep(0.4)
    a.d.type("ni")
    a.d.press("enter")
    return "あいうかなに"


def latin_and_back(a):
    """日本語入力を切って英字を打ち、戻す"""
    a.ime(False)
    a.d.type("abc")
    a.ime(True)
    a.d.type("kana")
    a.d.press("enter")
    return "abcかな"


def toggle_key(a):
    """半角/全角キーで切って、戻す"""
    a.d.press("kanji", gap=0.4)
    a.d.type("abc")
    a.d.press("kanji", gap=0.4)
    a.d.type("kana")
    a.d.press("enter")
    return "abcかな"


def select_converted(a):
    convert(a)
    need(wait(lambda: a.text() == "日本語", 5), f"最初の確定が違う: {a.text()!r}")
    a.d.press("a", "ctrl")
    a.d.press("convert", gap=0.8)


def reconvert(a):
    """確定した文字を選び、変換キーで選び直して、そのまま確定"""
    select_converted(a)
    a.d.press("enter")
    return "日本語"


def reconvert_cancel(a):
    """選び直しを Esc でやめると、元の文字に戻る"""
    select_converted(a)
    for _ in range(3):
        a.d.press("esc")
    return "日本語"


def reconvert_sentence(a):
    """間違いのある文を選んで変換キー: 押しただけでは変わらず、続けて Space を押せば直る(docs/adr/0109)"""
    typed, fixed = "明日の会議には来れると思います", "明日の会議には来られると思います"

    def converted(key, picture):
        a.d.press(key)
        need(wait(a.d.candidates, 20), f"候補の一覧が開かない: {picture}")  # 変換が終わると開く
        see(a, typed, picture, 0)

    a.d.type("asunokaiginihakorerutoomoimasu")
    converted("space", "reconvert-typed")
    a.d.press("enter", gap=0.5)
    for want in (typed, fixed):
        need(wait(lambda: a.text() == typed, 5), f"選ぶ前の文が違う: {a.text()!r}")
        a.d.press("a", "ctrl")
        converted("convert", "reconvert-kept")
        if want == fixed:
            a.d.press("space")
            see(a, fixed, "reconvert-fixed", 1)
        a.d.press("enter", gap=0.5)
    return fixed


def long_sentence(a):
    """長い文を変換して確定(中身は問わず、1 回だけ入ることを見る)"""
    a.d.type("asunokaiginoshiryouwomatometekarabuchouniokuttekudasai.", gap=0.01)
    a.d.press("space", gap=2.0)
    a.d.press("enter")
    wait(lambda: a.text().endswith("。"), 6)
    t = a.settled()
    need(t.count("。") == 1 and 15 <= len(t) <= 32 and t.count("会議") == 1, f"1 回だけ入るはず: {t!r}")
    return t


def space_through_sentence(a):
    """文の途中の言葉が、矢印を使わずに Space だけで変わり、候補の窓は打ち始めから動かない(docs/adr/0095・0104)。太い線は画像で見る"""
    def window(what):
        h = wait(a.d.candidates, 15)
        need(h, f"候補の窓が出ない: {what}")
        time.sleep(0.6)
        return a.d.rect(h)[0]

    a.d.type("hashi")
    a.d.press("space", gap=1)
    a.d.press("space")
    start = window("1 語")
    texts = []
    for times in (1, 2, 7):
        a.clear()
        a.d.type("kokonosobayanohasihakitanai", gap=0.01)
        a.d.press("space", gap=4.0)  # GPU のない PC では、変換に何秒かかかることがある
        for i in range(2, times + 1):
            a.d.press("space")
            left = window(f"Space {i} 回目")
            if i in (2, 7):
                shot(a.out / f"{a.name}-sentence-{i}.png")
            need(abs(left - start) <= 3, f"Space {i} 回目で、窓が打ち始めから動いた: {start} → {left}")
        if times == 1:
            shot(a.out / f"{a.name}-sentence-1.png")
        a.d.press("enter", gap=0.5)
        a.flush()
        wait(lambda: a.text().strip(), 4)
        texts.append(a.settled())
    first, second, last = texts
    # 先頭の「ここの」はそのままで、後ろの言葉が変わる。
    need(first.startswith("ここの") and second.startswith("ここの") and first != second,
         f"文の途中が変わっていない: {first!r} → {second!r}")
    return last


def mode_per_app(a):
    """このアプリで切っても別のアプリはオンのまま、戻っても切れたまま"""
    a.ime(False)
    a.d.type("abc")
    a.other.focus()
    a.d.type("kana")
    a.d.press("enter")
    wait(lambda: a.other.text() == "かな", 3)
    other = a.other.text()
    a.other.clear()
    a.focus()
    a.d.press("end", "ctrl")
    a.d.type("xyz")
    wait(lambda: a.text() == "abcxyz", 3)
    got = a.text()
    a.ime(True)
    need(other == "かな", f"別のアプリの入力モードまで変わった: {other!r}")
    need(got == "abcxyz", f"戻ったら入力モードが変わっていた: {got!r}")
    return "abcxyz"


def katakana_key(a):
    """F7 でカタカナにして確定"""
    a.d.type("asuteria")
    a.d.press("f7", gap=0.3)
    a.d.press("enter")
    return "アステリア"


def tab_prediction(a):
    """入力中の候補を Tab で選び、見えていた文字がそのまま入る(#309)"""
    a.d.type("arigatougo")
    need(wait(a.d.candidates, 5), "入力中の候補の窓が出ない")
    time.sleep(0.5)
    a.d.press("tab", gap=0.6)
    seen = a.text()  # ブラウザーでは、確定前の文字も読める
    a.d.press("enter")
    got = a.settled()
    need(got.startswith(("ありがとう", "有難う", "有り難う")) and got.count("ご") <= 1 and len(got) <= 16, f"候補が 1 つだけ入るはず: {got!r}")
    need(not isinstance(a, Web) or got == seen, f"見えていた {seen!r} と違うものが入った: {got!r}")
    return got


# 未確定の文字の下線に色を付けないアプリ(docs/adr/0106 の「出ないとき」)。
NO_RED_LINE = ("richedit", "console", "vscode")


def red_line(a):
    """アプリの窓に赤い線が見えるか。文字の縁のにじみと分けるため、横 1 列に赤い点が 20 個以上あるときだけ数える。"""
    from PIL import ImageGrab
    image = ImageGrab.grab(a.d.rect(a.hwnd)).convert("RGB")
    red = image.convert("L")
    red.putdata([1 if r > 180 and g < 110 and b < 110 else 0 for r, g, b in image.getdata()])
    width, dots = image.width, red.tobytes()
    return any(sum(dots[y * width:(y + 1) * width]) >= 20 for y in range(image.height))


def see_line(a, want, where):
    """赤い線が付く(want が偽なら消える)のを待つ。"""
    if a.name not in NO_RED_LINE:
        need(wait(lambda: red_line(a) == want, 20), f"赤い点線が{'付かない' if want else '残っている'}: {where}")


def see(a, want, picture, seconds):
    """確定前の文が want になるのを待って撮る。確定前の文を読めないアプリでは、seconds 秒待って撮るだけ。"""
    wait(lambda: a.text() == want, max(seconds, 15)) if isinstance(a, Web) else time.sleep(seconds)
    time.sleep(0.6)
    shot(a.out / f"{a.name}-{picture}.png")
    need(not isinstance(a, Web) or a.text() == want, f"画面の文: 期待 {want!r} / 実際 {a.text()!r}")


def mistake_notice(a):
    """言葉の間違い: ひらがなのうちから赤い点線が付き、変換すると一覧が開き、もう一度 Space を押すと直る(#394)"""
    a.d.type("asunokaiginihakorerutoomoimasu")
    started = time.monotonic()
    try:
        see_line(a, True, "ひらがなのうち")  # 裏の変換が終わったときに付く
    finally:
        print(f"    赤い点線を待った時間 {time.monotonic() - started:.1f} 秒", flush=True)
        see(a, "あすのかいぎにはこれるとおもいます", "mistake-reading", 0)
    a.d.press("space")
    see(a, "明日の会議には来れると思います", "mistake-typed", 12)  # GPU のない PC では、変換に何秒かかかることがある
    see_line(a, True, "変換した後")
    need(wait(a.d.candidates, 15), "1 回目の Space で候補の一覧が開かない")
    a.d.press("space")
    see(a, "明日の会議には来られると思います", "mistake-fixed", 1)
    see_line(a, False, "直した後")
    a.d.press("enter", gap=0.5)
    return "明日の会議には来られると思います"


def mistake_tab(a):
    """言葉の間違い: Tab でも、打ったとおりの行のすぐ下に正しい形があり、もう一度 Tab を押すと選べる(#394)"""
    typed, fixed = "明日の会議には来れると思います", "明日の会議には来られると思います"
    a.d.type("asunokaiginihakorerutoomoimasu")
    if a.name in NO_RED_LINE:
        time.sleep(12)  # 線が出ないアプリでは、裏の変換が終わる頃合いを見られない
    else:
        see_line(a, True, "ひらがなのうち")
    a.d.press("tab", gap=1)
    see(a, typed, "tab-typed", 0)
    need(wait(a.d.candidates, 5), "Tab の一覧が開かない")
    a.d.press("tab", gap=0.5)
    see(a, fixed, "tab-fixed", 0)
    a.d.press("enter", gap=0.5)
    return fixed


def mistake_left(a):
    """言葉の間違い: Enter なら打ったとおりに入り、続けて Space を押せば直る(#394)"""
    for spaces in (1, 2):  # 最後に直すので、「使わなかった」とは数えられない
        a.d.type("tuginosiaideomeibannkaisitai")
        a.d.press("space", gap=12)  # GPU のない PC では、変換に何秒かかかることがある
        need(wait(a.d.candidates, 15), "1 回目の Space で候補の一覧が開かない")
        if spaces == 2:
            a.d.press("space")
            time.sleep(1)
        a.d.press("enter", gap=0.5)
    return "次の試合で汚名挽回したい次の試合で汚名返上したい"


def click_back(a):
    """別の窓から戻るときの 1 回のクリックが、ダブルクリックにならない(#308)"""
    if not isinstance(a, Web):
        raise Skipped
    a.d.type("nihonngo")
    a.d.press("enter")
    a.settled()
    for _ in range(3):
        a.other.focus()
        time.sleep(0.8)
        before = len([e for e in a.state["log"] if e[0] == "click"])
        a.d.click(*a.spot())
        time.sleep(0.6)
        events = [e[0] for e in a.state["log"]]
        need("dblclick" not in events, "1 回のクリックがダブルクリックになった")
        need(events.count("click") == before + 1, f"クリックの数が違う: {events.count('click') - before}")
    return "にほんご"


def server_restart(a):
    """打っている途中で変換サーバーが落ちても、10 秒以内にまた変換できる"""
    a.d.type("nihon")
    subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
    time.sleep(0.3)
    a.d.type("ngo")
    end = time.monotonic() + 10
    while True:
        a.clear()
        a.ime(True)
        want = convert(a)
        a.flush()
        if a.settled() == want or time.monotonic() > end:
            return want


def fixed_from_start(a):
    """間違いを「自動で直す」設定: Space のときにもう直っていて、Esc で打ったとおりに戻る(#394)。橙の点線は画像で見る"""
    typed, fixed = "明日の会議には来れると思います", "明日の会議には来られると思います"
    config = asteria_paths.profile_dir() / "config1.db"
    before = config.read_bytes() if config.exists() else b""

    def restart_with(data):
        subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
        time.sleep(0.5)
        config.write_bytes(data)

    restart_with(before + b"\x98\x0e\x01")  # asteria_mistake_action(227 番)を「自動で直す」(1)に
    try:
        ime_ready(a)
        a.d.type("asunokaiginihakorerutoomoimasu")
        a.d.press("space")
        see(a, fixed, "fixed-from-start", 12)
        a.d.press("esc")
        see(a, typed, "fixed-back", 1)
        a.d.press("space")
        see(a, fixed, "fixed-again", 1)
        a.d.press("enter", gap=0.5)
    finally:
        restart_with(before)
    return fixed


class _Process(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("usage", w.DWORD), ("pid", w.DWORD), ("heap", ctypes.c_size_t), ("module", w.DWORD),
                ("threads", w.DWORD), ("parent", w.DWORD), ("priority", w.LONG), ("flags", w.DWORD), ("name", w.WCHAR * 260)]


def kill_servers(seconds):
    """seconds 秒の間、変換サーバーが始まるたびに、使えるようになる前に止める。止めた数を返す。"""
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateToolhelp32Snapshot.restype = k.OpenProcess.restype = w.HANDLE
    k.Process32FirstW.argtypes = k.Process32NextW.argtypes = [w.HANDLE, ctypes.POINTER(_Process)]
    k.TerminateProcess.argtypes, k.CloseHandle.argtypes = [w.HANDLE, w.UINT], [w.HANDLE]
    killed, end = set(), time.monotonic() + seconds
    while time.monotonic() < end:
        every = k.CreateToolhelp32Snapshot(2, 0)  # TH32CS_SNAPPROCESS
        one = _Process(size=ctypes.sizeof(_Process))
        more = k.Process32FirstW(every, ctypes.byref(one))
        while more:
            if one.name.lower() == "mozc_server.exe" and one.pid not in killed:
                h = k.OpenProcess(1, False, one.pid)  # PROCESS_TERMINATE
                if h:
                    if k.TerminateProcess(h, 1):
                        killed.add(one.pid)
                    k.CloseHandle(h)
            more = k.Process32NextW(every, ctypes.byref(one))
        k.CloseHandle(every)
        time.sleep(0.002)
    return len(killed)


def killed_while_starting(a):
    """変換サーバーが起動の途中で何度も止められても(更新の間に起きる)、アプリを開き直さずにまた変換できる"""
    killed = []
    killer = threading.Thread(target=lambda: killed.append(kill_servers(4)))
    killer.start()
    while killer.is_alive():
        a.d.type("nihon", gap=0.1)
        a.d.press("esc")
    need(killed and killed[0] >= 2, f"起動の途中で止められなかった: {killed}")
    end = time.monotonic() + 15
    while True:
        try:
            a.clear()
        except Failed:
            # 止められたときに打ちかけだった文字が、消すキーを受け取らずに残ることがある(Firefox)。
            # 使う人と同じように打ち続けて、戻るかを見る。
            if time.monotonic() > end:
                raise
            a.d.type("nihon", gap=0.1)
            a.d.press("esc")
            continue
        a.ime(True)
        want = convert(a)
        a.flush()
        if a.settled() == want or time.monotonic() > end:
            return want


# 最後まで試せたが、外れた操作があったときの終了コード(道具が途中で止まったときの 1 と分ける)。
OUT_OF_ORDER = 3
CASES = [convert, at_once, enter_twice, enter_twice_by_hand, edit_after_commit, off_at_once, switched_off_at_once,
         switched_off_while_typing, type_on_at_once, space_twice, cancel_at_once, fast_typing, go_on_typing,
         backspace, cancel, pick_with_keys, pick_with_mouse, leave_and_return, click_while_typing, latin_and_back,
         toggle_key, reconvert, reconvert_cancel, reconvert_sentence, long_sentence, space_through_sentence, katakana_key, tab_prediction,
         mistake_notice, mistake_tab, mistake_left, click_back, mode_per_app]
LAST = [server_restart, fixed_from_start, killed_while_starting]  # 変換サーバーを止めるので、最後に試す
APPS = dict(notepad=Notepad, edit=Host, richedit=Host, wpf=Wpf, edge=Edge, edge_editable=EdgeEditable, chrome=Chrome,
            firefox=Firefox, vscode=VSCode, console=Console)


# --- 動かす -----------------------------------------------------------------------------------

def run(cmd, ok=(0,), **kw):
    p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", **kw)
    if p.returncode not in ok:
        raise RuntimeError(f"終了コード {p.returncode}: {cmd[0]}\n{p.stdout}{p.stderr}")
    return p.stdout


def tasklist(*args):
    out = run(["tasklist", *args, "/FO", "CSV", "/NH"])
    return [line.strip('"').split('","') for line in out.splitlines() if line.startswith('"')]


def shot(path):
    with contextlib.suppress(Exception):
        from PIL import ImageGrab
        ImageGrab.grab().save(path)


def asteria_pids():
    return {r[0]: r[1] for r in tasklist() if r[0].lower() in ("mozc_server.exe", "mozc_renderer.exe")}


def ime_ready(a):
    """日本語入力をオンにし、サーバーが立ち上がって「かな」が入るまで待つ。"""
    seen = None
    for _ in range(12):
        a.ime(True)
        a.d.type("kana")
        a.d.press("enter", gap=0.6)
        a.flush()
        seen = a.settled(0.3)
        a.clear()
        if seen == "かな":
            return
        time.sleep(1)
    raise Failed(f"日本語入力にならない: {seen!r}")


def run_case(a, case, folder):
    """1 回で通れば終わり。外れたら 3 回まで試し、いつも外れるのか、たまに外れるのかを分ける。"""
    row = {"case": case.__name__, "about": case.__doc__, "attempts": []}
    for attempt in range(3):
        started = time.monotonic()
        try:
            if a.other.text():
                a.other.focus()
                a.other.clear()
            for h, _ in error_dialogs(a.d):  # 前の操作で出た窓が、次の操作の邪魔をしないように
                a.d.u.PostMessageW(h, 0x0010, 0, 0)  # WM_CLOSE
                time.sleep(0.5)
            a.focus()
            a.clear()
            a.ime(True)
            want = case(a)
            a.flush()
            wait(lambda: a.text() == want and not a.composing(), 5)
            time.sleep(0.3)  # 遅れて増えないか
            need(a.text() == want, f"期待 {want!r} / 実際 {a.text()!r}")
            need(not a.composing(), "確定していない")
            shown = error_dialogs(a.d)
            need(not shown, f"エラーの窓が出た: {shown and shown[0][1]}")
            row["attempts"].append({"ok": True})
        except Skipped:
            return None
        except Failed as e:
            shot(folder / f"{a.name}-{case.__name__}-{attempt}.png")
            shown = error_dialogs(a.d)
            error = str(e) if not shown or "エラーの窓" in str(e) else f"{e}(エラーの窓: {shown[0][1]})"
            row["attempts"].append({"ok": False, "error": error, "log": getattr(a, "state", {}).get("log")})
        row["attempts"][-1]["seconds"] = round(time.monotonic() - started, 1)
        if attempt == 0 and row["attempts"][0]["ok"]:
            break
    ok = sum(t["ok"] for t in row["attempts"])
    row["result"] = "ok" if ok == len(row["attempts"]) else "flaky" if ok else "fail"
    return row


def run_app(name, desk, out, cases):
    result = {"app": name, "cases": []}
    a = APPS[name](desk, out, name, 0)
    kind = "edit" if name == "notepad" else "notepad"
    if not shutil.which("notepad.exe"):  # Windows Sandbox にはメモ帳がない
        kind = "richedit" if name == "edit" else "edit"
    a.other = APPS[kind](desk, out, kind, 380)  # 移る先の、もう 1 つの窓
    try:
        for x in (a.other, a):
            x.start()
            ime_ready(x)
        loaded = tasklist("/M", "mozc_tip64*")
        # コマンドの窓は、窓の持ち主として中で動くプログラムを返す。部品を読み込むのは、窓を描く conhost.exe のほう。
        result["tip_loaded"] = (any(r[0].lower() == "conhost.exe" for r in loaded) if name == "console"
                                else str(desk.pid(a.hwnd)) in [r[1] for r in loaded])
        before = asteria_pids()
        for case in [c for c in cases if c.__name__ not in a.skip]:
            row = run_case(a, case, out)
            if row is None:
                continue
            result["cases"].append(row)
            errors = [t["error"] for t in row["attempts"] if not t["ok"]]
            print(f"  {name:14}{row['case']:20}{row['result']:6}{errors[0] if errors else ''}", flush=True)
        after = asteria_pids()
        result["restarted"] = sorted(k for k in before if after.get(k) != before[k])
        for case in LAST:
            result["cases"].append(run_case(a, case, out))
            print(f"  {name:14}{case.__name__:20}{result['cases'][-1]['result']}", flush=True)
    except Failed as e:
        shot(out / f"{name}-start.png")
        result["error"] = str(e)
        print(f"  {name}: 続けられない: {e}", flush=True)
    finally:
        a.close()
        a.other.close()
    return result


def excel_like(out):
    """Excel の「入力規則」で入力モードが替わる表(#373)。セルの決まりと、実際のオン・オフを比べる。"""
    rows = []
    for kind in ("child", "none"):
        path = out / f"excel-{kind}.txt"
        subprocess.run([str(out / "ExcelLikeProbe.exe"), CLSID, PROFILE, kind, str(path)], timeout=120)
        need(path.is_file(), f"表の結果がない: {kind}")
        toggled, bad = 0, []
        for line, cell in zip(path.read_text(encoding="utf-8").splitlines(), "10100123223455545", strict=True):
            what, state = line[:28].strip(), dict(x.split("=", 1) for x in line[28:].split("|")[0].split())
            want = state["rule"] != "0"
            if what.startswith("press"):  # 半角/全角キー。1 回目でオフ、2 回目で元に戻る
                toggled += 1
                want = want != bool(toggled % 2)
            if (state["open"] == "1") != want or state["cell"] != cell:
                bad.append(line.split("|")[0].strip())
        rows.append({"case": f"excel_{kind}", "about": "セルごとの入力モードの決まり", "result": "fail" if bad else "ok",
                     "attempts": [{"ok": not bad, "error": " / ".join(bad)}]})
        print(f"  {'excel_like':14}{kind:20}{rows[-1]['result']:6}{' / '.join(bad)}", flush=True)
    return {"app": "excel_like", "cases": rows}


def explorer_rename(desk, out):
    """エクスプローラーで名前を変える。Enter 1 回目で文字、2 回目で名前が決まる。"""
    rows = []
    folder = Path(tempfile.mkdtemp()) / f"asteria-rename-{os.getpid()}"
    folder.mkdir()
    subprocess.run(["explorer.exe", str(folder)])
    hwnd = wait(lambda: next((h for h in desk.windows() if desk.cls(h) == "CabinetWClass" and folder.name in desk.text(h)), None), 30, 0.2)
    need(hwnd, "エクスプローラーの窓が出ない")
    desk.u.MoveWindow(hwnd, 0, 0, 900, 500, True)
    for name, keys, want in (("rename_convert", "nihonngo", "日本語"), ("rename_fast", "toukyou", "東京"), ("rename_cancel", "nihonngo", "a")):
        got = []
        for attempt in range(3):
            target = folder / "a"
            for old in folder.iterdir():
                old.rmdir()
            target.mkdir()
            time.sleep(0.5)
            desk.u.SetForegroundWindow(hwnd)
            left, top, right, bottom = desk.rect(hwnd)
            desk.click(right - 60, bottom - 60)
            desk.press("f5", gap=1.5)  # 表示が古いと、消したフォルダの名前を変えようとする
            desk.press("a", "ctrl", gap=0.3)
            desk.press("f2", gap=0.6)
            desk.press("ime_on", gap=0.4)
            fast = name == "rename_fast"
            desk.type(keys, gap=0.004 if fast else 0.015)
            desk.press("space", gap=0 if fast else 0.6)
            for _ in range(4 if name == "rename_cancel" else 0):
                desk.press("esc")
            if name != "rename_cancel":
                desk.press("enter", gap=0 if fast else 0.3)
                desk.press("enter")
            wait(lambda: [p.name for p in folder.iterdir()] == [want], 4)
            got.append([p.name for p in folder.iterdir()])
            if got[-1] != [want]:
                shot(out / f"{name}-{attempt}.png")
            elif attempt == 0:
                break
        good = sum(g == [want] for g in got)
        rows.append({"case": name, "about": "ファイル名の変更", "result": "ok" if good == len(got) else "flaky" if good else "fail",
                     "attempts": [{"ok": g == [want], "error": f"期待 {want!r} / 実際 {g}"} for g in got]})
        print(f"  {'explorer':14}{name:20}{rows[-1]['result']:6}{got}", flush=True)
    desk.u.PostMessageW(hwnd, 0x10, 0, 0)
    return {"app": "explorer", "cases": rows}


SPECIAL = ("excel_like", "explorer")


def report(results):
    mark = {"ok": "○", "flaky": "△", "fail": "×"}
    apps = [r for r in results if r["app"] not in SPECIAL]
    lines = ["# アプリの表", "", "○ 通った、△ たまに外れる、× いつも外れる、空欄 試していない", ""]
    if apps:
        lines += ["| 操作 | " + " | ".join(r["app"] for r in apps) + " |", "| --- |" + " --- |" * len(apps)]
        for c in [*CASES, *LAST]:
            cells = [next((mark[x["result"]] for x in r["cases"] if x["case"] == c.__name__), "") for r in apps]
            lines.append(f"| {c.__doc__}({c.__name__}) | " + " | ".join(cells) + " |")
    lines += [f"\n- {r['app']}: " + "、".join(f"{c['case']} {mark[c['result']]}" for c in r["cases"]) for r in results if r not in apps]
    lines += ["", "## 外れ", ""]
    for r in results:
        if r.get("error"):
            lines.append(f"- {r['app']}: 続けられない — {r['error']}")
        if r.get("restarted"):
            lines.append(f"- {r['app']}: 途中で入れ替わったプロセス {r['restarted']}(落ちた?)")
        if r.get("tip_loaded") is False:
            lines.append(f"- {r['app']}: Asteria の部品が読み込まれていない")
        lines += [f"- {r['app']} {c['case']}: {t['error']}" for c in r["cases"] for t in c["attempts"] if not t["ok"]]
    return "\n".join(lines) + "\n"


def failed(r):
    return bool(r.get("error") or r.get("restarted") or r.get("tip_loaded") is False or
                any(c["result"] != "ok" for c in r["cases"]))


def prepare(msi, out):
    net, bench = Path(os.environ["WINDIR"]) / "Microsoft.NET/Framework64/v4.0.30319", ROOT / "eval" / "imebench"
    csc = [str(net / "csc.exe"), "/nologo", "/platform:x64", "/target:winexe", "/r:System.Windows.Forms.dll", "/r:System.Drawing.dll"]
    wpf = [f"/r:{net / 'WPF' / n}" for n in ("PresentationFramework.dll", "PresentationCore.dll", "WindowsBase.dll")]
    run([*csc, *wpf, "/r:System.Xaml.dll", f"/out:{out / 'AppHosts.exe'}", str(bench / "AppHosts.cs")])
    console = [x if x != "/target:winexe" else "/target:exe" for x in csc]
    run([*console, *wpf, "/r:System.Xaml.dll", f"/out:{out / 'ConsoleHost.exe'}", str(bench / "AppHosts.cs")])
    run([*csc, f"/out:{out / 'ExcelLikeProbe.exe'}", str(bench / "ExcelLikeProbe.cs")])
    for one in msi:
        print(f"導入: {one}", flush=True)
        run(["msiexec", "/i", str(one), "/qn", "/norestart", "/L*v", str(out / f"install-{one.stem}.log")], ok=(0, 3010),
            timeout=900)
    # 新しく開くアプリの入力方式を Asteria にする(利用者が既定にしたのと同じ)。
    run(["powershell", "-NoProfile", "-Command",
         f"$l = New-WinUserLanguageList ja-JP; $l[0].InputMethodTips.Clear(); $l[0].InputMethodTips.Add('{TIP}');"
         f"Set-WinUserLanguageList $l -Force; Set-WinDefaultInputMethodOverride -InputTip '{TIP}'"])
    run([str(out / "AppHosts.exe"), "activate"])


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--msi", type=Path, nargs="+", default=[], help="順に入れてから試す。付けなければ、入っているものを試す")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--apps", default=",".join([*APPS, *SPECIAL]))
    ap.add_argument("--cases", default=",".join(c.__name__ for c in CASES), help="打つ操作。同じものを並べると、その回数だけ打つ")
    args = ap.parse_args()
    if not disposable():
        raise SystemExit("キーとマウスを送るので、使い捨ての Windows(GitHub Actions・Windows Sandbox)でだけ動かす")
    os.environ["ASTERIA_DISPOSABLE_WINDOWS"] = "1"
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    prepare([m.resolve() for m in args.msi], out)
    desk = Desk()
    shot(out / "desktop.png")
    named = {c.__name__: c for c in CASES}
    cases = [named[n] for n in args.cases.split(",")]  # 同じ操作を並べれば、その回数だけ打つ(まれな外れを探すとき)。
    results = []
    for name in args.apps.split(","):
        started = time.monotonic()
        try:
            results.append(excel_like(out) if name == "excel_like" else explorer_rename(desk, out) if name == "explorer"
                           else run_app(name, desk, out, cases))
        except Failed as e:
            shot(out / f"{name}-start.png")
            results.append({"app": name, "cases": [], "error": str(e)})
        results[-1]["seconds"] = round(time.monotonic() - started)
        (out / "apps.json").write_text(json.dumps(results, ensure_ascii=False, indent=1), encoding="utf-8")
        (out / "apps.md").write_text(report(results), encoding="utf-8")
    print(report(results))
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(report(results))
    return OUT_OF_ORDER if any(map(failed, results)) else 0


if __name__ == "__main__":
    sys.exit(main())
