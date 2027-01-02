"""本物のアプリに日本語を打ち、文字の消失・二重入力・モードの取り違えがないかを表にする。

  python mozc/tools/app_matrix.py --msi Asteria64.msi --out app-matrix [--apps notepad,edge ...] [--cases ...] [--multitype]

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
import msvcrt
import os
import random
import re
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
VK = dict(enter=0x0D, space=0x20, esc=0x1B, back=0x08, delete=0x2E, up=0x26, down=0x28, left=0x25, right=0x27, end=0x23,
          convert=0x1C, ime_on=0x16, ime_off=0x1A, kanji=0x19, hankaku=0xF4, shift=0x10, ctrl=0x11, a=0x41, b=0x42, z=0x5A, tab=0x09, home=0x24,
          hiragana=0xF2, f2=0x71, f5=0x74, f6=0x75, f7=0x76, f8=0x77, f9=0x78, f10=0x79, caps=0x14, eisu=0xF0, muhenkan=0x1D, apps=0x5D)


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
            scan = self.u.VkKeyScanW(ord(ch))
            vk, shift = scan & 0xFF, scan >> 8
            need(scan >= 0 and shift in (0, 1), f"打てない文字: {ch}")
            hold = [VK["shift"]] if shift else []
            self.send(*[self.key(v, False) for v in (*hold, vk)], *[self.key(v, True) for v in (vk, *hold)])
            if gap:
                time.sleep(gap)

    def write(self, text):
        """文字をそのまま入れる(日本語入力を通さない)。日本語入力を切ってから呼ぶ。"""
        units = text.encode("utf-16-le")
        for ch in (int.from_bytes(units[n:n + 2], "little") for n in range(0, len(units), 2)):
            down, up = _Input(type=1), _Input(type=1)
            down.u.ki, up.u.ki = _Key(0, ch, 4, 0, 0), _Key(0, ch, 6, 0, 0)  # KEYEVENTF_UNICODE
            self.send(down, up)
            time.sleep(0.01)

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

    def text(self, h, size=16384):
        """窓の文字(WM_GETTEXT)。止まっている窓は待たない。"""
        b, got = ctypes.create_unicode_buffer(size), ctypes.c_size_t()
        self.u.SendMessageTimeoutW(h, 0x0D, size, ctypes.cast(b, ctypes.c_void_p), 2, 2000, ctypes.byref(got))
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

    def choose(self, *names):
        """開いているメニューから、名前に names のどれかがある項目を選ぶ。矢印キーで選ぶ(場所は、窓の拡大率で食い違う)。"""
        window = wait(lambda: self.shown("#32768"), 3)
        need(window, "メニューが出ない")
        got = ctypes.c_size_t()
        self.u.SendMessageTimeoutW(window, 0x1E1, 0, None, 2, 2000, ctypes.byref(got))  # MN_GETHMENU
        menu, items = w.HMENU(got.value), []
        for n in range(self.u.GetMenuItemCount(menu)):
            name = ctypes.create_unicode_buffer(256)
            self.u.GetMenuStringW(menu, n, name, 256, 0x400)  # MF_BYPOSITION
            items.append(name.value)
        at = next((n for n, item in enumerate(items) if any(name in item for name in names)), None)
        need(at is not None and not self.u.GetMenuState(menu, at, 0x400) & 3, f"選べる項目がない: {items}")
        picked = lambda: self.u.GetMenuState(menu, at, 0x400) & 0x80  # MF_HILITE
        for _ in items:
            self.press("up")
            if wait(picked, 0.3):
                break
        need(picked(), f"項目を選べない: {items[at]}")
        self.press("enter")

    def candidates(self):
        return self.shown("KotoriCandidateWindow")

    def notice(self):
        """カーソルのそばの小さな札(入力モードの印も同じ窓)。"""
        return self.shown("KotoriIndicatorWindow")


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
    skip = ()  # この名前で始まる操作は、このアプリでは意味がない
    only = ()  # 書いてあれば、この操作だけを試す
    also = ()  # 決まったアプリだけで試す操作のうち、試すもの
    first = "かな"  # MultiType で、開いてすぐに「kana」と打って Enter を押したときに入る文字
    whole = False  # 校正で、選んだ所の全体を 1 つの変換中の文として開くか(ブラウザーと、その部品で作られたアプリ。docs/adr/0110)

    def __init__(self, desk, out, name, top):
        self.d, self.out, self.name, self.top = desk, out, name, top
        self.kind = name.removesuffix("32")
        self.marker = f"asteria-{name}-{int(time.time() * 1000) % 10**8}"
        self.proc = self.hwnd = self.reopened = None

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

    def select_all(self):
        self.d.press("a", "ctrl")

    def clear(self):
        """欄を空にする。キーは前面の窓に届くので、先に focus() しておく。"""
        need(self.d.u.GetForegroundWindow() == self.hwnd, f"前面にない窓を空にしようとした: {self.name}")
        for _ in range(3):
            self.d.press("esc")
        self.select_all()
        self.d.press("delete")
        need(wait(lambda: self.text() == "", 4), f"欄を空にできない: {self.text()!r}")

    def close(self):
        if self.proc:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(self.proc.pid)], capture_output=True)


class Notepad(App):
    def launch(self):
        f = Path(tempfile.mkdtemp()) / f"{self.marker}.txt"
        f.write_text("", encoding="utf-8")
        # 右端で折り返す。折り返さないと、長い文は確定する前と後で場所が変わり、窓が重なったかを見分けられない。
        run(["reg", "add", r"HKCU\Software\Microsoft\Notepad", "/v", "fWrap", "/t", "REG_DWORD", "/d", "1", "/f"])
        self.proc = subprocess.Popen(["notepad.exe", str(f)])

    def text(self):
        for h in self.d.windows(self.hwnd):
            if self.d.cls(h) in ("Edit", "RichEditD2DPT"):
                return self.d.text(h).replace("\r\n", "\n").replace("\r", "\n")
        raise Failed("メモ帳の入力欄が見つからない")


class Host(App):
    """AppHosts.exe の窓(WPF・EDIT・RichEdit)。題に中身が出る。"""
    exe = "AppHosts.exe"

    def launch(self):
        self.proc = subprocess.Popen([str(self.out / self.exe), self.kind, self.marker])

    def text(self):
        return self.d.text(self.hwnd).partition("|")[2].replace("\r\n", "\n")


class Pair(Host):
    """EDIT の上に、もう 1 つ EDIT がある窓。text() で読むのは下の欄。"""
    only = ("proofread_other_box",)

    def above(self):
        return min((h for h in self.d.windows(self.hwnd) if "EDIT" in self.d.cls(h).upper()), key=lambda h: self.d.rect(h)[1])


class Old(Host):
    """昔の作り(ANSI)のアプリの EDIT。文字の場所を、字でなくバイトで数え、選んだ字を日本語入力に渡さない。

    字を Shift_JIS で持つので、日本語の Windows でだけ試せる(GitHub の Windows は英語。Sandbox で試す)。
    """

    def launch(self):
        need(ctypes.windll.kernel32.GetACP() == 932, "日本語の Windows でだけ試せる")
        super().launch()

    def select_all(self):  # Ctrl+A が効かない
        self.d.press("home", "ctrl")
        self.d.press("end", "ctrl", "shift")


class Own(Host):
    """自分で字を描くアプリ(サクラエディタや Excel など)の入力欄。文章の中の場所を、日本語入力に渡さない。"""
    only = ("convert", "enter_twice", "cancel", "reconvert", "reconvert_by_app", "reconvert_from_off", "reconvert_cancel",
            "proofread_whole", "proofread_from_off", "proofread_random")


class Wpf(Host):
    off_key = "kanji"

    def ime(self, on):
        # WPF は VK_IME_ON・VK_IME_OFF を知らず、IME に渡さない。日本語キーボードのキーで切り替える。
        self.d.press("hiragana" if on else "kanji", gap=0.4)


def in_32_bits(app):
    """同じ窓の、32 ビットのアプリ。昔の業務アプリはほとんどが 32 ビットで、日本語入力も 32 ビットの部品(mozc_tip32)を読み込む。"""
    return type(app.__name__ + "32", (app,), {"exe": "AppHosts32.exe"})


class Console(App):
    """コマンドの窓。1 行ずつ読むプログラムを動かし、受け取った行を見る。"""
    first = "kana"
    also = ("mt_command",)
    skip = ("click_while_typing", "reconvert", "pick_with_mouse", "long_sentence", "tab_prediction", "mode_per_app",
            "edit_after_commit", "type_over", "proofread")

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


class Terminal(Console):
    """Windows Terminal。Windows の新しい作りの、コマンドの窓。"""
    only = ("convert", "at_once", "mt_english", "mt_mixed", "mt_command")

    def launch(self):
        if not shutil.which("wt.exe"):
            raise Skipped("Windows Terminal がない")
        self.file = Path(tempfile.mkdtemp()) / "lines.txt"
        self.file.write_text("", encoding="utf-8")
        self.base = 0
        self.proc = subprocess.Popen(["wt.exe", "-w", "new", "new-tab", "--suppressApplicationTitle", "--title", self.marker,
                                      str(self.out / "ConsoleHost.exe"), "console", self.marker, str(self.file)])

    def close(self):
        # GitHub の Windows では、試験を動かしている窓も Windows Terminal。全部を終わらせると、試験ごと止まる。
        if self.hwnd:
            self.d.u.PostMessageW(self.hwnd, 0x10, 0, 0)  # WM_CLOSE
            wait(lambda: not self.d.u.IsWindow(self.hwnd), 5, 0.1)


class VSCode(App):
    """VS Code。すぐに保存する設定にして、ファイルの中身を見る。"""
    extension = "txt"
    whole = True

    def launch(self):
        exe = os.environ.get("VSCODE_EXE", "")
        need(Path(exe).is_file(), "VS Code がない(VSCODE_EXE)")
        home = Path(tempfile.mkdtemp())
        (home / "User").mkdir()
        (home / "User" / "settings.json").write_text(json.dumps({
            "files.autoSave": "afterDelay", "files.autoSaveDelay": 50, "workbench.startupEditor": "none", "update.mode": "none",
            "telemetry.telemetryLevel": "off", "editor.quickSuggestions": False, "editor.wordBasedSuggestions": "off",
            "editor.autoClosingQuotes": "never", "editor.autoClosingBrackets": "never", "editor.acceptSuggestionOnEnter": "off",
            "editor.suggestOnTriggerCharacters": False, "editor.parameterHints.enabled": False, "editor.inlineSuggest.enabled": False,
            "editor.minimap.enabled": False, "editor.wordWrap": "on", "security.workspace.trust.enabled": False, "chat.disableAIFeatures": True,
            "workbench.secondarySideBar.defaultVisibility": "hidden", "extensions.ignoreRecommendations": True}), encoding="utf-8")
        self.file = home / f"{self.marker}.{self.extension}"
        self.file.write_text("", encoding="utf-8")
        self.proc = subprocess.Popen([exe, "--user-data-dir", str(home), "--extensions-dir", str(home / "ext"), "--skip-welcome",
                                      "--skip-release-notes", "--disable-gpu", "-n", str(self.file)])

    def text(self):
        return self.file.read_text(encoding="utf-8").replace("\r\n", "\n")


class VSCodeProgram(VSCode):
    """VS Code で、プログラムのファイルを開いた窓。"""
    extension = "js"
    first = "kana"
    only = ("mt_code", "mt_code_string", "mt_code_toggle")


PAGE = """<!doctype html><meta charset=utf-8><title>MARKER</title>
<style>body{margin:0}.f{box-sizing:border-box;width:100vw;height:100vh;font:24px sans-serif;border:0;outline:0}</style>
FIELD<script>
const f=document.querySelector('.f');let seq=0,log=[],composing=false;f.focus();
const value=()=>f.value!==undefined?f.value:f.innerText.replace(/\\n$/,'').replace(/\\u00a0/g,' ');
const marked=()=>f.selectionEnd!==undefined?f.selectionEnd-f.selectionStart:getSelection().toString().length;
const down=()=>Math.round(f.scrollTop+document.scrollingElement.scrollTop);
let first=null;FIRST
function send(){fetch('/state',{method:'POST',body:JSON.stringify({seq:++seq,value:value(),composing,marked:marked(),down:down(),first,html:f.innerHTML,log:log.slice(-60)})}).catch(()=>{})}
for(const n of ['compositionstart','compositionupdate','compositionend','input','click','dblclick'])f.addEventListener(n,e=>{
 if(e.type=='compositionstart')composing=true;if(e.type=='compositionend')composing=false;
 log.push([e.type,e.data,e.inputType,value()]);send()});
let later;const soon=()=>{clearTimeout(later);later=setTimeout(send,100)};
document.addEventListener('selectionchange',soon);document.addEventListener('scroll',soon,true);
document.addEventListener('keydown',e=>{if(e.key=='F9'){e.preventDefault(); // 字数の上限を、いまの字数にする。もう 1 度押すと、なくす
 if(f.maxLength<0)f.maxLength=f.value.length;else f.removeAttribute('maxlength')}
 if(e.key=='F8'){e.preventDefault();document.execCommand('insertText',false,'\\t')}}); // Tab キーでは、次の欄へ移る
send();
</script>"""


# クリックされたら、はじめの行の、画面の中の場所を覚える(段落を 3 回のクリックで選ぶため)。
FIRST_LINE = """document.addEventListener('mousedown',e=>{const r=devicePixelRatio;first=[Math.round((e.screenX-e.clientX+60)*r),Math.round((e.screenY-e.clientY+14)*r)]});"""

# 文章をページが自分で持つ編集欄。Discord・Teams などの作りをまねて、段落ごとに箱を分け、変換が始まると選んでいる所を全部消し、
# 決まった字をそこに入れる。変換中の所が、選んでいる所と違うと、ほかの字が消える(docs/adr/0110)。
MODEL_PAGE = """<!doctype html><meta charset=utf-8><title>MARKER</title>
<style>body{margin:0}.f{box-sizing:border-box;width:100vw;height:100vh;overflow:auto;white-space:pre-wrap;font:24px sans-serif;outline:0}</style>
FIELD<script>
const f=document.querySelector('.f');let seq=0,log=[],composing=false,text='',begin=0,end=0,seen=0,later,first=null;FIRST
const shown=()=>composing?[...f.childNodes].map(p=>p.textContent).join('\\n'):text;
function send(){fetch('/state',{method:'POST',body:JSON.stringify({seq:++seq,value:shown(),composing,marked:getSelection().toString().length,down:Math.round(f.scrollTop),first,html:f.innerHTML,log:log.slice(-60)})}).catch(()=>{})}
const start=i=>text.split('\\n').slice(0,i).reduce((n,x)=>n+x.length+1,0);
function count(node,at){if(node==f)return Math.min(start(at),text.length); // 文章の頭からの字数
 let p=node;while(p.parentNode!=f)p=p.parentNode;const r=document.createRange();r.selectNodeContents(p);r.setEnd(node,at);
 return start([...f.childNodes].indexOf(p))+r.toString().length}
function read(){const s=getSelection();if(composing||!s.rangeCount||!f.contains(s.anchorNode))return;
 const r=s.getRangeAt(0);seen=performance.now();begin=count(r.startContainer,r.startOffset);end=count(r.endContainer,r.endOffset)}
document.addEventListener('selectionchange',()=>{clearTimeout(later);later=setTimeout(()=>{read();send()},Math.max(0,100-performance.now()+seen))});
function render(){const want=text.split('\\n');while(f.childNodes.length>want.length)f.lastChild.remove(); // 変わった段落だけを書き直す
 want.forEach((x,i)=>{let p=f.childNodes[i];if(!p||p.nodeName!='DIV'){const made=document.createElement('div');p?p.replaceWith(made):f.append(made);p=made}
  if(!x)p.innerHTML='<br>';else if(p.textContent!=x||p.childNodes.length!=1||p.firstChild.nodeType!=3)p.textContent=x});
 let n=begin,i=0;while(n>want[i].length)n-=want[i++].length+1;
 const p=f.childNodes[i];getSelection().collapse(want[i]?p.firstChild:p,n)}
function put(added){text=text.slice(0,begin)+added+text.slice(end);begin=end=begin+added.length;render()}
f.addEventListener('compositionstart',e=>{log.push([e.type,e.data,begin,end]);
 if(end>begin&&text[end-1]=='\\n'&&(!begin||text[begin-1]=='\\n'))end--; // 段落の終わりの改行まで選んでいたら、改行は残す
 if(end>begin)put('');composing=true;send()});
f.addEventListener('compositionupdate',e=>{log.push([e.type,e.data]);send()});
f.addEventListener('compositionend',e=>{composing=false;put(e.data);log.push([e.type,e.data,text]);send()});
f.addEventListener('beforeinput',e=>{if(e.isComposing||e.inputType.includes('Composition'))return;e.preventDefault();read();
 if(e.inputType=='insertText')put(e.data);else if(e.inputType.startsWith('insert'))put('\\n');
 else{if(begin==end)e.inputType.includes('Forward')?end++:begin=Math.max(0,begin-1);put('')}
 log.push([e.inputType,e.data,text]);send()});
for(const n of ['input','scroll'])f.addEventListener(n,send);
render();f.focus();send();
</script>"""


class Web(App):
    """ブラウザー。ページが中身とイベントを手元のサーバーに送るので、読むために触らない。"""
    whole = True
    paths = []
    page = PAGE
    field = "<textarea class=f></textarea>"

    def options(self, profile):
        return [f"--user-data-dir={profile}", "--no-first-run", "--no-default-browser-check", "--disable-sync"]

    def launch(self):
        exe = next((p for p in self.paths if Path(p).is_file()), None)
        need(exe, "このブラウザーが入っていない")
        self.state = {"seq": 0, "value": "", "log": []}
        self.asked = 0
        app = self
        page = self.page.replace("MARKER", self.marker).replace("FIELD", self.field).replace("FIRST", FIRST_LINE, 1).encode()

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                app.asked += 1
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

    def start(self):
        try:
            super().start()
        except Failed as e:
            if self.hwnd:
                raise
            # 2026-12-31 20:30〜21:30(UTC)に、Edge がページを開かないまま止まることが 3 回あった(まだ打つ前)。原因は分かっていない。
            # 後で前の版・Asteria なしと並べて数えたときは、どれも 0 回だった。1 回だけ開き直し、そのことを表の下に書く。
            self.reopened = f"{e}。ページを取りに来た回数 {self.asked}"
            print(f"    {self.name}: {self.reopened}。開き直す", flush=True)
            shot(self.out / f"{self.name}-start-0.png")
            self.close()
            super().start()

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


class EdgePassword(Edge):
    field = "<input class=f type=password autocomplete=off>"
    first = "kana"
    only = ("mt_password",)


class EdgeModel(EdgeEditable):
    page = MODEL_PAGE
    only = ("convert", "leave_with_caret_back", "reconvert", "reconvert_from_off", "reconvert_cancel", "reconvert_leave", "proofread", "proofread_from_off",
            "proofread_fast", "proofread_cancel", "proofread_type_on", "proofread_leave", "proofread_click_on", "proofread_part", "proofread_lines",
            "proofread_far", "proofread_mouse", "proofread_random", "proofread_nothing", "proofread_notice", "proofread_ai", "proofread_ai_wait",
            "proofread_ai_later", "proofread_ai_stop", "proofread_ai_leave", "proofread_ai_away")


class Chrome(Web):
    paths = [r"C:\Program Files\Google\Chrome\Application\chrome.exe"]


# 暗い背景に白い文字の入力欄。
DARK = '<textarea class=f style="background:#1e1e1e;color:#f0f0f0;caret-color:#f0f0f0"></textarea>'


class ChromeDark(Chrome):
    field = DARK
    only = ("focus_mark",)


class Firefox(Web):
    paths = [r"C:\Program Files\Mozilla Firefox\firefox.exe"]

    def options(self, profile):
        # 初回の案内(利用規約)が入力欄を隠すので、試験用のプロファイルでは出さない。
        prefs = {"browser.aboutwelcome.enabled": False, "browser.preonboarding.enabled": False,
                 "termsofuse.bypassNotification": True, "browser.shell.checkDefaultBrowser": False,
                 "datareporting.policy.dataSubmissionPolicyBypassNotification": True,
                 # Firefox の案内と実験も止める。「タスクバーに固定しますか?」の窓が打っている途中に出て、Firefox が応答しなくなることがあった(2026-12-29)。
                 "app.normandy.enabled": False, "app.shield.optoutstudies.enabled": False, "nimbus.rollouts.enabled": False,
                 "messaging-system.rsexperimentloader.enabled": False, "datareporting.healthreport.uploadEnabled": False,
                 **{f"browser.newtabpage.activity-stream.asrouter.providers.{name}": "" for name in (
                     "onboarding", "cfr", "message-groups", "messaging-experiments")}}
        (Path(profile) / "user.js").write_text("".join(f"user_pref({json.dumps(k)}, {json.dumps(v)});\n" for k, v in prefs.items()))
        return ["-no-remote", "-profile", profile]


class FirefoxDark(Firefox):
    field = DARK
    only = ("focus_mark",)


class FirefoxModel(Firefox):
    page, field, only = MODEL_PAGE, EdgeModel.field, EdgeModel.only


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


def space_twice_newline(a):
    """Space を 2 回 → Enter を 2 回、と間を空けずに押す(2 番目の候補で確定し、そこで改行する)"""
    ((keys, word),) = next_places(a, 1)
    a.d.type(keys, gap=0.004)
    for key in ("space", "space", "enter", "enter"):
        a.d.press(key, gap=0)
    a.d.type("kana")
    a.d.press("enter")
    a.flush()
    wait(lambda: a.lines()[1:] == ["かな"], 8)
    first, rest = (a.lines() + [""])[0], a.lines()[1:]
    need(rest == ["かな"] and first == first.strip(), f"改行が消えたか、空白が入った: {a.text()!r}")
    need(first not in (word, to_kana(keys)), f"2 番目の候補でない: {first!r}")
    return a.settled()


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


def replace_all(a, gap, n=1):
    """変換して確定(n 語) → 全部選ぶ → 打つ。選んだ文字が消えて、打った文字だけが残るまで待つ"""
    words = next_places(a, n)
    for keys, _ in words:
        a.d.type(keys, gap=0.004)
        for key in ("space", "enter"):
            a.d.press(key, gap=gap)
    a.d.press("a", "ctrl", gap=gap)
    a.d.type("kana", gap=0.004)
    a.d.press("enter", gap=gap)
    wait(lambda: a.text() == "かな", 15)  # 変換サーバーが立ち上がった直後は、変換に何秒かかかる
    need(a.text() == "かな", f"「{'」「'.join(w for _, w in words)}」を選んで打った: {a.settled()!r}")


def type_over(a):
    """文字を選んで打つと、選んだ文字が消えて置き換わる。確定してすぐ選んでも同じ"""
    replace_all(a, 0.6)
    for n in (1, 2):
        a.clear()
        replace_all(a, 0, n)
    return "かな"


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


def leave_with_caret_back(a):
    """打っている途中でカーソルを戻してから、別の窓へ移る。カーソルより後ろの字も消えない"""
    a.d.type("nihonngo")
    for _ in range(2):
        a.d.press("left")
    time.sleep(0.4)
    a.other.focus()
    time.sleep(0.6)
    need(a.other.text() == "", f"別の窓に文字が入った: {a.other.text()!r}")
    a.focus()
    time.sleep(0.4)
    a.d.press("enter")  # 移った時に確定していれば、ここで改行が入る。
    whole = lambda: a.text().replace("\n", "") == "にほんご"
    return a.text() if wait(whole, 3) else "にほんご"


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


BY_APP = ("wpf", "edit", "own")  # F9 を押すと、アプリの側から選び直しを頼む窓(AppHosts.cs)


def starters(a):
    """選び直しと校正を始めるキー。"""
    return ("convert", "f9") if a.kind in BY_APP else ("convert",)


def select_converted(a, key="convert"):
    convert(a)
    need(wait(lambda: a.text() == "日本語", 5), f"最初の確定が違う: {a.text()!r}")
    a.select_all()
    a.d.press(key, gap=0.8)


def reconvert(a):
    """確定した文字を選び、変換キーで選び直して、そのまま確定"""
    select_converted(a)
    a.d.press("enter")
    return "日本語"


def reconvert_from_off(a):
    """日本語入力を切ってから、確定した文字を選んで変換キーを押しても、選び直せる"""
    for key in starters(a):
        a.clear()
        convert(a)
        need(wait(lambda: a.text() == "日本語", 5), f"最初の確定が違う: {a.text()!r}")
        a.ime(False)
        a.select_all()
        a.d.press(key, gap=0.8)
        a.d.press("enter")
        need(a.settled() == "日本語", f"{key}: {a.text()!r}")
    return "日本語"


def reconvert_cancel(a):
    """選び直しを Esc でやめると、元の文字に戻る"""
    select_converted(a)
    for _ in range(3):
        a.d.press("esc")
    return "日本語"


def typed_once(a, text):
    """クリックした所に続けて打つ。それがどこか 1 か所にだけ入り、ほかの字は text のままか。"""
    a.d.type("hai")
    a.d.press("enter")
    seen = a.settled()
    need(seen.count("はい") == 1 and seen.replace("はい", "") == text, f"期待 {text!r} のどこかに「はい」 / 実際 {seen!r}")
    return seen


def reconvert_leave(a):
    """選び直しの途中で、同じ欄の別の所をクリックしてすぐに打つと、見えていた字が残り、打った字はそこに入る"""
    a.d.type("asuteria")
    a.d.press("f7", gap=0.3)
    a.d.press("enter")
    need(wait(lambda: a.text() == "アステリア", 5), f"選ぶ前の字が違う: {a.text()!r}")
    a.select_all()
    a.d.press("convert", gap=0.8)
    a.d.press("f6", gap=0.4)  # ひらがな。候補から選ぶと学習して、後の操作の答えが変わる
    a.d.click(*a.spot())
    return typed_once(a, "あすてりあ")


def select_line(a, line, click=True):
    """上から line 番目の段落を、後ろの改行まで選ぶ。ブラウザーのはじめの段落は、3 回のクリックで選ぶ。"""
    if click and line == 0 and isinstance(a, Web):
        for _ in range(3):
            a.d.click(*a.state["first"])
        time.sleep(0.3)
        return
    a.d.press("home", "ctrl")
    for _ in range(line):
        a.d.press("down")
    a.d.press("down", "shift", gap=0.4)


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
        a.select_all()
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
    for times in (7, 1, 2):
        a.clear()
        a.d.type("kokonosobayanohasihakitanai", gap=0.01)
        a.d.press("space", gap=4.0)  # GPU のない PC では、変換に何秒かかかることがある
        for i in range(2, times + 1):
            a.d.press("space")
            left = window(f"Space {i} 回目")
            if i == times:
                shot(a.out / f"{a.name}-sentence-{i}.png")
            need(abs(left - start) <= 3, f"Space {i} 回目で、窓が打ち始めから動いた: {start} → {left}")
        if times == 7:
            continue  # 決めない。珍しい候補(椅は)を覚えると、次のアプリでは 1 番目になり、順番が変わる。
        if times == 1:
            shot(a.out / f"{a.name}-sentence-1.png")
        a.d.press("enter", gap=0.5)
        a.flush()
        wait(lambda: a.text().strip(), 4)
        texts.append(a.settled())
    first, second = texts
    # 先頭の「ここの」はそのままで、後ろの言葉が変わる。
    need(first.startswith("ここの") and second.startswith("ここの") and first != second,
         f"文の途中が変わっていない: {first!r} → {second!r}")
    return second


# 未確定の文字の下線に色を付けないアプリ(docs/adr/0106 の「出ないとき」)。
NO_RED_LINE = ("richedit", "console", "vscode")
# 選んでいる文節の線と背景(tip_display_attributes.cc の kFocusLineColor・kFocusBackColor)。
FOCUS_LINE, FOCUS_BACK = (47, 123, 255), (207, 227, 255)


def focus_area(a):
    """選んでいる文節の青い線の (左, 上, 右, 下) と、線の上に背景の色が付いているか、読める文字の点の数。線がなければ None。"""
    from PIL import ImageGrab
    image = ImageGrab.grab(a.d.rect(a.hwnd)).convert("RGB")
    dots, width = list(image.getdata()), image.width
    rows = [y for y in range(image.height) if dots[y * width:(y + 1) * width].count(FOCUS_LINE) >= 20]
    if not rows:
        return None
    line = dots[rows[0] * width:(rows[0] + 1) * width]
    left, right = line.index(FOCUS_LINE), width - line[::-1].index(FOCUS_LINE)
    text = image.crop((left, rows[0] - 24, right, rows[0] - 1))
    # 同じ色だけを数える。Chrome のタブの色(211, 227, 253)が、とても近い。
    return (left, rows[0], right, rows[-1] + 1), list(text.getdata()).count(FOCUS_BACK) >= 100, text_under(text)


def focus_mark(a):
    """文節が 2 つ以上あるとき、選んでいる文節に青い線と背景が付き、文字が読める。1 語だけのときは付かない(docs/adr/0118)"""
    shows = a.name not in NO_RED_LINE
    a.d.type("hashi")
    a.d.press("space", gap=2.0)
    shot(a.out / f"{a.name}-focus-word.png")
    need(not shows or not focus_area(a), "1 語だけの変換に、青い線が付いている")
    a.clear()
    a.d.type("kokonosobayanohasihakitanai", gap=0.01)
    a.d.press("space", gap=1.0)
    if shows:
        wait(lambda: focus_area(a), 20)
    else:
        time.sleep(4)
    time.sleep(0.5)
    shot(a.out / f"{a.name}-focus-sentence.png")
    if shows:
        found = focus_area(a)
        need(found, "選んでいる文節に、青い線が付かない")
        line, back, letters = found
        print(f"    青い線 {line}、背景 {'あり' if back else 'なし'}、読める文字の点 {letters}", flush=True)
        # Chrome と Edge と WPF は、変換中の文字の背景の色を使わない(docs/adr/0118)。
        need(back != isinstance(a, (Chrome, Edge, Wpf)), f"背景の色が、{'付いている' if back else '付かない'}")
        need(letters >= 20, f"選んでいる文節の文字が読めない(点 {letters})")
    a.d.press("enter", gap=0.5)
    a.flush()
    wait(lambda: a.text().strip(), 4)
    t = a.settled()
    need(t.startswith("ここの"), f"変換した文のはず: {t!r}")
    return t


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


def text_under(image):
    """切り出した絵に、地の色と明るさの大きく違う点(文字)がいくつあるか。"""
    gray = image.convert("L")
    ground = max(enumerate(gray.histogram()), key=lambda x: x[1])[0]
    return sum(n for level, n in enumerate(gray.histogram()) if abs(level - ground) > 90)


def window_below_lines(a):
    """確定前の文が何行にも折り返しても、候補の窓が文に重ならない(#452)"""
    from PIL import ImageGrab
    a.d.u.MoveWindow(a.hwnd, 0, a.top, 520, 370, True)
    try:
        time.sleep(0.5)
        a.d.type("kyouhaasakaraamegafutteitanode" * 5, gap=0.01)
        a.d.press("space", gap=4.0)  # GPU のない PC では、変換に何秒かかかることがある
        # まだ変換を待っている間に押した Space は数えない(session.cc の kQuickMove)。窓が出るまで押す。
        for _ in range(4):
            a.d.press("space")
            h = wait(a.d.candidates, 5)
            if h:
                break
        need(h, "候補の窓が出ない")
        time.sleep(0.8)
        left, top, right, bottom = a.d.rect(h)
        shot(a.out / f"{a.name}-below-open.png")
        # 確定すると窓が消え、同じ文が同じ場所に残る。窓のあった所に字があれば、隠していた。
        a.d.press("enter", gap=0.5)
        need(wait(lambda: not a.d.candidates(), 5), "確定しても候補の窓が残っている")
        time.sleep(0.5)
        shot(a.out / f"{a.name}-below-closed.png")
        _, _, app_right, app_bottom = a.d.rect(a.hwnd)
        # アプリの窓の下の縁(コンソールのほかは、文字数などの出る帯がある)から先は見ない。
        area = (left + 12, top + 4, min(right, app_right) - 24, min(top + 90, bottom, app_bottom - (10 if a.name == "console" else 40)))
        hidden = text_under(ImageGrab.grab(area)) if area[2] > area[0] and area[3] > area[1] else 0
        print(f"    候補の窓 {(left, top, right, bottom)}、その下にあった字の点 {hidden}", flush=True)
        need(hidden < 20, f"候補の窓が、打っている文に重なっている(字の点 {hidden})")
    finally:
        a.d.u.MoveWindow(a.hwnd, 0, a.top, 720, 370, True)
        time.sleep(0.3)
    a.flush()
    t = a.settled()
    need(t.count("雨") == 5, f"5 回くり返した文のはず: {t!r}")
    return t


def katakana_key(a):
    """F7 でカタカナにして確定"""
    a.d.type("asuteria")
    a.d.press("f7", gap=0.3)
    a.d.press("enter")
    return "アステリア"


def tab_prediction(a):
    """Tab を押してから「生成中...」を経てできた一覧の、見えていた文字がそのまま入る(#309、#485)"""
    a.d.type("arigatougo")
    need(wait(a.d.candidates, 5), "入力中の候補の窓が出ない")
    time.sleep(0.5)
    a.d.press("tab", gap=0.1)
    shot(a.out / f"{a.name}-tab-0.png")  # 見え方は画像で見る。作っている間と、できた一覧。
    need(a.d.candidates(), "作っている間に窓が消えた")
    time.sleep(4.0)
    shot(a.out / f"{a.name}-tab-1.png")
    need(a.d.candidates(), "一覧の窓が出ない")
    seen = a.text()  # ブラウザーでは、確定前の文字も読める
    a.d.press("enter")
    got = a.settled()
    need(got.startswith(("ありがとう", "有難う", "有り難う")) and got.count("ご") <= 1 and len(got) <= 16, f"候補が 1 つだけ入るはず: {got!r}")
    need(not isinstance(a, Web) or got == seen, f"見えていた {seen!r} と違うものが入った: {got!r}")
    return got


def tab_at_once(a):
    """窓が出る前に Tab を押しても、Space で出る文(二歩 ではなく 日本)が一覧の先頭に来て、Enter で入る(#485)"""
    a.d.type("nihon")
    a.d.press("tab", gap=0.1)
    need(wait(a.d.candidates, 5), "一覧の窓が出ない")
    time.sleep(4.0)
    shot(a.out / f"{a.name}-tab-at-once.png")  # 見え方は画像で見る。
    a.d.press("enter", gap=0.5)
    return "日本"


def tab_escape(a):
    """「生成中...」の間の Esc は、作るのだけをやめ、打った文字を残す(#485)"""
    a.d.type("asuhaamegahurisoudesu")
    need(wait(a.d.candidates, 5), "入力中の候補の窓が出ない")
    a.d.press("tab", gap=0.05)
    a.d.press("esc", gap=1.0)
    a.d.press("space", gap=2.0)
    a.d.press("enter", gap=0.5)
    a.flush()
    t = a.settled()
    # 速い PC では、Esc の前に一覧ができていることもある。そのときも、打った文字に戻るだけ。
    need("雨が降りそう" in t and t.count("雨") == 1, f"変換した文が 1 回だけ入るはず: {t!r}")
    return t


def window_while_waiting(a):
    """手を止めると候補の窓が出て、続きを打つと消え(#481)、また止めると出たまま残り、Space で変換できる"""
    a.d.type("asuhaamega")
    need(wait(a.d.candidates, 5), "手を止めても候補の窓が出ない")
    a.d.type("hu")
    need(wait(lambda: not a.d.candidates(), 2, 0.01), "続きを打っても候補の窓が残っている")
    a.d.type("risoudesu")
    need(wait(a.d.candidates, 5), "また手を止めても候補の窓が出ない")
    for i in range(3):  # 見え方は画像で見る。答えが出る前・途中・出た後。
        shot(a.out / f"{a.name}-waiting-{i}.png")
        time.sleep(0.2 if i == 0 else 4.0)
    need(a.d.candidates(), "答えが出た後に候補の窓がない")
    a.d.press("space", gap=2.0)
    a.d.press("enter", gap=0.5)
    need(wait(lambda: not a.d.candidates(), 5), "確定しても候補の窓が残っている")
    a.flush()
    t = a.settled()
    need("雨が降りそう" in t and t.count("雨") == 1, f"変換した文が 1 回だけ入るはず: {t!r}")
    return t


_server_jobs = {}  # 変換サーバーのプロセス番号 → その CPU を絞る入れ物(Windows のジョブ)


@contextlib.contextmanager
def slow_server(cpus):
    """遅い PC の代わり。変換サーバーが使える CPU の時間を、CPU cpus 個ぶんまでに絞る。使わせる CPU を 1 つにするだけでは、速い機械
    (EPYC 9V45 など)は「思考中...」が出る前に答えを出す。その CPU をほかの仕事と取り合わせると、AI の計算がほとんど進まなくなる。"""
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateJobObjectW.restype = k.OpenProcess.restype = ctypes.c_void_p
    pid = int(asteria_pids()["mozc_server.exe"])
    if pid not in _server_jobs:
        job, process = k.CreateJobObjectW(None, None), k.OpenProcess(0x101, False, pid)  # PROCESS_SET_QUOTA | PROCESS_TERMINATE
        need(process and k.AssignProcessToJobObject(ctypes.c_void_p(job), ctypes.c_void_p(process)),
             f"CPU を絞れない: {ctypes.get_last_error()}")
        k.CloseHandle(ctypes.c_void_p(process))
        _server_jobs[pid] = job

    def limit(rate):  # JobObjectCpuRateControlInformation。1 は有効、4 は上限を超えたら次の区切りまで動かさない。
        value = (w.DWORD * 2)(5 if rate else 0, rate)
        need(k.SetInformationJobObject(ctypes.c_void_p(_server_jobs[pid]), 15, value, ctypes.sizeof(value)),
             f"CPU を絞れない: {ctypes.get_last_error()}")
    limit(max(1, round(cpus * 10000 / os.cpu_count())))
    try:
        yield
    finally:
        limit(0)


def slow_pc(a):
    """遅い PC でも、Space の答えを待つ間は「思考中...」が出たまま残り(点滅しない)、答えが出ると消える"""
    with slow_server(0.4):
        a.d.type("ashitanokaiginosiryouwogogosanjimadeniokuttekudasai", gap=0.03)
        a.d.press("space", gap=0)
        t0 = time.monotonic()
        need(wait(a.d.candidates, 6, 0.02), "待っている間に「思考中...」の窓が出ない")
        shown = time.monotonic()
        for i in range(3):  # 見え方は画像で見る。
            time.sleep(0.15)
            shot(a.out / f"{a.name}-slow-space-{i}.png")
        need(wait(lambda: not a.d.candidates(), 40, 0.01), "答えが出ても「思考中...」の窓が残っている")
        print(f"    窓が出るまで {shown - t0:.2f} 秒、消えるまで {time.monotonic() - t0:.2f} 秒", flush=True)
        need(not wait(a.d.candidates, 0.6, 0.01), "待っている間に「思考中...」の窓が消えたり出たりする")
        a.d.press("enter", gap=0.5)
    a.flush()
    t = a.settled()
    need("会議" in t and "資料" in t and t.count("会議") == 1, f"変換した文が 1 回だけ入るはず: {t!r}")
    return t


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
    if a.kind not in NO_RED_LINE:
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
    if a.kind in NO_RED_LINE:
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


# 書き終えた文章の校正(docs/adr/0110)。2 文目には間違いがない。直すと、1 文目は字が増え、4 文目は減る。
WRITTEN = ("明日の会議には来れると思います。", "天気がよい。", "次の試合で汚名挽回したい。", "今日は休まさせていただきます。")
FIXED = ("明日の会議には来られると思います。", "天気がよい。", "次の試合で汚名返上したい。", "今日は休ませていただきます。")


def text_box(a):
    """窓の中の、EDIT か RichEdit。"""
    return next(h for h in a.d.windows(a.hwnd) if "EDIT" in a.d.cls(h).upper())


def write_text(a, sentences, between="", on=True):
    """文章を入れる。on でなければ、日本語入力を切ったままにする。"""
    a.ime(False)
    for n, sentence in enumerate(sentences):
        if n and between == "\n":
            a.d.press("enter")
        elif n and between and isinstance(a, (Web, Wpf)):
            a.d.press("f8")  # タブを入れる
        elif n and between:
            a.d.u.SendMessageW(text_box(a), 0xC2, 1, between)  # EM_REPLACESEL
        a.d.write(sentence)
    if on:
        a.ime(True)
    text = between.join(sentences)
    need(wait(lambda: a.text() == text, 5), f"文章が入らない: {a.text()!r}")


def write_and_proofread(a, sentences, between="", key="convert", on=True):
    """文章を入れ、全部を選んで変換キーを押す。"""
    write_text(a, sentences, between, on)
    a.select_all()
    if isinstance(a, Firefox):
        time.sleep(0.4)  # 選んだことを IME が知る前に変換キーが届くと、何も始まらない(公開している版でも同じ)
    a.d.press(key)


def under_word(a):
    """一覧が、赤い点線の付いた言葉のすぐ下にあるか。何行もある文で、一覧が直す言葉を隠していないかを見る。"""
    from PIL import ImageGrab
    window, corner = a.d.candidates(), a.d.rect(a.hwnd)
    if not window:
        return False
    left, top = (x - y for x, y in zip(a.d.rect(window)[:2], corner))
    image = ImageGrab.grab(corner).convert("RGB")
    for y in range(max(0, int(top) - 16), min(image.height, int(top) + 7)):
        row = image.crop((0, y, image.width, y + 1)).getdata()
        run = []  # 続いている赤い点
        for x, (r, g, b) in enumerate(row):
            if r > 180 and g < 110 and b < 110:
                run = [*run, x] if run and x - run[-1] <= 8 else [x]
                if len(run) >= 6 and abs(run[0] - left) < 50:  # 行の右端で折り返すと、1 字分の 7 点しか写らないことがある
                    return True
    return False


def opened(a, sentences, picture, between=""):
    """間違いのある文が開き、字はまだ変わっていない。一覧は、直す言葉のすぐ下にある。"""
    need(wait(a.d.candidates, 10), f"一覧が開かない: {picture}")
    see(a, between.join(sentences), picture, 0)
    if a.kind not in (*NO_RED_LINE, "own"):  # own は、文章の中の場所を答えない
        need(wait(lambda: under_word(a), 3), f"一覧が、直す言葉のすぐ下にない: {picture}")


def finished(a, picture):
    """終わって、札が出たところを撮る。"""
    need(wait(lambda: not a.d.candidates(), 3), f"終わっても一覧が残っている: {picture}")
    time.sleep(0.4)
    shot(a.out / f"{a.name}-{picture}.png")


def fix_and_go(a, gap=0.4, picture=""):
    """開いている間違いを直して、次へ進む。picture があれば、直した所を撮る。"""
    a.d.press("space", gap=gap)
    if picture:
        shot(a.out / f"{a.name}-{picture}.png")
    a.d.press("enter", gap=gap)


def proofread(a, key="convert"):
    """書き終えた文章を選んで変換キー: 間違いの文が順に開き、Space で直し、Enter で次へ移る(docs/adr/0110)"""
    write_and_proofread(a, WRITTEN, key=key)
    opened(a, WRITTEN, "proofread-1")
    fix_and_go(a, picture="proofread-1-fixed")
    opened(a, FIXED[:2] + WRITTEN[2:], "proofread-2")
    fix_and_go(a)
    opened(a, FIXED[:3] + WRITTEN[3:], "proofread-3")
    fix_and_go(a, 0.2)
    finished(a, "proofread-done")
    return "".join(FIXED)


def proofread_by_app(a):
    """選び直しをアプリの側から頼まれても、同じように順に直せる(Word や Excel の頼み方。wpf は TSF、edit は IMM32 で頼む)"""
    if a.kind not in BY_APP:
        raise Skipped
    return proofread(a, key="f9")


def proofread_by_menu(a):
    """入力欄の右クリックのメニューの「再変換」でも、間違いを直せる"""
    if a.kind not in ("edit", "old"):
        raise Skipped
    write_and_proofread(a, WRITTEN[:1], key="apps")
    a.d.choose("再変換", "Reconver")
    opened(a, WRITTEN[:1], "proofread-menu")
    fix_and_go(a)
    finished(a, "proofread-menu-done")
    return FIXED[0]


def proofread_whole(a):
    """選んだ所しか分からない入力欄でも、1 行なら順に直せる。行をまたいだら、1 文ずつ選ぶように札で伝える"""
    if a.kind != "own":
        raise Skipped
    # 尋ねられて字を渡すアプリ(サクラエディタなど)、尋ねられると自分から頼むアプリ(Excel)、メニューなどで頼むとき。
    for way, key in (("f7", "convert"), ("f8", "convert"), ("f7", "f9")):
        name = f"proofread-whole-{way}-{key}"
        a.d.press(way)
        write_and_proofread(a, WRITTEN, key=key)
        for n in range(3):
            opened(a, WRITTEN, f"{name}-{n + 1}")
            fix_and_go(a)
        finished(a, f"{name}-done")
        need(a.text() == "".join(FIXED), f"直した文: 期待 {''.join(FIXED)!r} / 実際 {a.text()!r}")
        a.clear()
        write_and_proofread(a, WRITTEN, "\n", key)
        need(wait(a.d.notice, 3), "札が出ない")
        finished(a, f"{name}-lines")
        need(a.text() == "\n".join(WRITTEN), f"開けない文章が変わった: {a.text()!r}")
        a.clear()
    return ""


def reconvert_by_app(a):
    """選び直しをアプリの側から頼まれ、間違いがなければ、ふつうの選び直しになる(Word や Excel の頼み方)"""
    if a.kind not in BY_APP:
        raise Skipped
    select_converted(a, key="f9")
    a.d.press("enter")
    return "日本語"


def proofread_from_off(a):
    """日本語入力を切ったままでも校正できる(人が書いた文を読んでいるときは、切ってあることが多い)。間違いがなければ、切れたまま"""
    for key in starters(a):
        write_and_proofread(a, WRITTEN[2:], key=key, on=False)
        opened(a, WRITTEN[2:], f"proofread-off-{key}")
        fix_and_go(a)
        fix_and_go(a, 0.2)
        need(wait(lambda: not a.d.candidates(), 3), "終わっても一覧が残っている")
        need(a.settled() == "".join(FIXED[2:]), f"{key}: {a.text()!r}")
        a.clear()
    write_and_proofread(a, FIXED, on=False)
    need(wait(a.d.notice, 3), "札が出ない")
    a.d.press("end", "ctrl")  # Firefox の End は、折り返した 1 行目の終わりへ行く
    a.d.type("abc")
    return "".join(FIXED) + "abc"


def proofread_fast(a):
    """校正で Space と Enter を続けて速く押しても、改行が入ったり、文がこわれたりしない"""
    write_and_proofread(a, WRITTEN)
    need(wait(a.d.candidates, 10), "一覧が開かない")
    for _ in range(3):
        fix_and_go(a, 0.02)
    return "".join(FIXED)


@contextlib.contextmanager
def filled_up(a):
    """欄の字数の上限を、いまの字数ぴったりにする。昔の作りの欄では、バイト数で数える。終わったら、上限をなくす。"""
    def limit(on):
        if isinstance(a, (Web, Wpf)):
            a.d.press("f9" if isinstance(a, Web) else "f10")
            return
        size = len(a.text().encode("cp932")) if isinstance(a, Old) else len(a.text())
        a.d.u.SendMessageW(text_box(a), 0xC5, size if on else 1000000, 0)  # EM_SETLIMITTEXT

    limit(True)
    try:
        yield
    finally:
        limit(False)


def proofread_full(a):
    """字数の上限ぴったりまで書いた欄で、直すと 1 字増える文を直す: 終わりの字を、黙ってなくさない。窓に直接頼める欄では、書いた文に
    戻し、ほかの欄では、入らなかったと札に出す(Ctrl+Z で書いた文に戻る)"""
    if a.kind not in ("edit", "old", "richedit", "wpf", "edge", "chrome", "firefox"):
        raise Skipped
    text, fixed = "".join(WRITTEN[:2]), "".join(FIXED[:2])
    write_text(a, WRITTEN[:2])
    with filled_up(a):
        a.select_all()
        a.d.press("convert")
        need(wait(a.d.candidates, 10), "一覧が開かない")
        fix_and_go(a)
        time.sleep(1)
        shot(a.out / f"{a.name}-proofread-full.png")
        time.sleep(2.5)  # 直した数の札は 2.5 秒で消える。入らなかったと伝える札は 6 秒出る
        shown = a.d.notice()
        now = a.settled()
    if now == fixed:  # 上限を超えて入る欄
        return fixed
    need(shown, f"黙って字をなくした: {now!r}")
    for _ in range(3):
        if a.settled() == text:
            break
        a.d.press("z", "ctrl", gap=0.4)
    return text


def proofread_cancel(a):
    """校正の途中で Esc: 開いていた文は書いたとおりに戻り、決めた文は直ったまま、そこで終わる"""
    write_and_proofread(a, WRITTEN)
    opened(a, WRITTEN, "proofread-cancel-1")
    a.d.press("space", gap=0.4)
    a.d.press("esc", gap=0.4)
    finished(a, "proofread-cancel-2")
    a.flush()
    see(a, "".join(WRITTEN), "proofread-cancel-3", 0)
    a.select_all()
    a.d.press("convert")
    for done in range(2, 4):
        need(wait(a.d.candidates, 10), "一覧が開かない")
        fix_and_go(a)
        need(wait(a.d.candidates, 5), f"{done} つ目の一覧が開かない")
    a.d.press("space", gap=0.4)
    a.d.press("esc", gap=0.4)
    finished(a, "proofread-cancel-4")
    return "".join(FIXED[:3] + WRITTEN[3:])


def proofread_type_on(a):
    """校正の途中で続けて打つ: 見えているとおりに決まり、打った字が、変換中だった所のすぐ後ろに入る。ほかの文は書いたとおり"""
    write_and_proofread(a, WRITTEN)
    need(wait(a.d.candidates, 10), "一覧が開かない")
    a.d.press("space", gap=0.4)
    a.d.type("hai")
    a.d.press("enter", gap=0.4)
    finished(a, "proofread-type-on")
    return FIXED[0] + ("".join(WRITTEN[1:]) + "はい" if a.whole else "はい" + "".join(WRITTEN[1:]))


def proofread_leave(a):
    """校正の途中で、ほかの所をクリックするか別の窓へ移ると、見えているとおりに残って、そこで終わる"""
    write_and_proofread(a, WRITTEN)
    opened(a, WRITTEN, "proofread-leave-1")
    a.d.click(*a.spot())
    finished(a, "proofread-leave-2")
    a.select_all()
    a.d.press("convert")
    opened(a, WRITTEN, "proofread-leave-3")
    fix_and_go(a)
    opened(a, FIXED[:1] + WRITTEN[1:], "proofread-leave-4")
    a.other.focus()
    finished(a, "proofread-leave-5")
    time.sleep(1)
    need(a.other.text() == "", f"別の窓に文字が入った: {a.other.text()!r}")
    a.focus()
    time.sleep(1)
    need(not a.d.candidates(), "戻ったら一覧が開いた")
    return FIXED[0] + "".join(WRITTEN[1:])


def proofread_click_on(a):
    """校正の途中で、直してから同じ欄の別の所をクリックしてすぐに打つと、直した字が残り、打った字はそこに入る"""
    write_and_proofread(a, WRITTEN)
    opened(a, WRITTEN, "proofread-click")
    a.d.press("space", gap=0.4)
    a.d.click(*a.spot())
    return typed_once(a, FIXED[0] + "".join(WRITTEN[1:]))


def proofread_other_box(a):
    """校正の途中で、直してから同じ窓の別の欄をクリックしてすぐに打つと、直した字は元の欄に、打った字は移った欄に入る"""
    if not isinstance(a, Pair):
        raise Skipped
    above = a.above()
    a.d.u.SendMessageW(above, 0x0C, 0, "")  # WM_SETTEXT
    write_and_proofread(a, WRITTEN)
    opened(a, WRITTEN, "proofread-box")
    a.d.press("space", gap=0.4)
    left, top, right, bottom = a.d.rect(above)
    a.d.click((left + right) // 2, (top + bottom) // 2)
    a.d.type("hai")
    a.d.press("enter")
    need(wait(lambda: a.d.text(above) == "はい", 5), f"移った欄の字が違う: {a.d.text(above)!r}")
    return FIXED[0] + "".join(WRITTEN[1:])


def proofread_part(a):
    """文章の真ん中の 2 文だけを選んで校正すると、そこだけが直り、間違いのある前後の文もそのまま残る"""
    write_text(a, WRITTEN)
    a.d.press("home", "ctrl")
    for _ in WRITTEN[0]:
        a.d.press("right", gap=0.02)
    for _ in WRITTEN[1] + WRITTEN[2]:
        a.d.press("right", "shift", gap=0.02)
    time.sleep(0.3)
    a.d.press("convert")
    opened(a, WRITTEN, "proofread-part")
    fix_and_go(a, 0.5)
    return WRITTEN[0] + WRITTEN[1] + FIXED[2] + WRITTEN[3]


def nothing_in_line(a):
    """直し終えたはじめの段落を、後ろの改行まで選んで変換キーを押すと、間違いがないことを札で伝える"""
    need(wait(lambda: not a.composing() and not a.d.notice(), 60), "前の校正の札が消えない")
    select_line(a, 0, click=not isinstance(a, Firefox))  # Firefox は、3 回のクリックでは改行を選ばない
    a.d.press("convert")
    need(wait(a.d.notice, 5), "間違いのない 1 行で、札が出ない")
    time.sleep(0.4)
    shot(a.out / f"{a.name}-proofread-line-nothing.png")
    need(not a.d.candidates(), "間違いのない 1 行で、一覧が開いた")


def proofread_lines(a):
    """段落をまたいで校正しても、改行はそのまま残る。ブラウザーでは、開かずに札で伝え、1 段落ずつ選べば直せる"""
    write_and_proofread(a, WRITTEN, "\n")
    if not a.whole:
        opened(a, WRITTEN, "proofread-lines", "\n")
        for _ in range(3):
            fix_and_go(a, 0.5)
        nothing_in_line(a)
        return "\n".join(FIXED)
    need(wait(a.d.notice, 3), "札が出ない")
    see(a, "\n".join(WRITTEN), "proofread-lines", 0)
    need(not a.d.candidates(), "段落をまたいでいるのに、一覧が開いた")
    now = list(WRITTEN)
    for line in (0, 2, 3):
        if line == 3:  # 最後の段落の後ろに、改行はない
            a.d.press("end", "ctrl")
            a.d.press("home", "shift", gap=0.4)
        else:
            select_line(a, line)
        a.d.press("convert")
        opened(a, now, f"proofread-lines-{line + 1}", "\n")
        fix_and_go(a, 0.5)
        now[line] = FIXED[line]
    nothing_in_line(a)
    return "\n".join(FIXED)


def proofread_table(a):
    """表のようにタブで区切った文章でも、間違いのある所が順に開き、タブはそのまま残る。RichEdit では、段落の中の改行でも試す。
    ブラウザーでは、開かずに札で伝える"""
    if a.kind not in ("edit", "old", "richedit", "wpf", "edge", "chrome", "firefox"):
        raise Skipped
    for between in ("\v", "\t") if a.kind == "richedit" else ("\t",):
        a.clear()
        write_and_proofread(a, WRITTEN, between)
        if a.whole:
            need(wait(a.d.notice, 3), "札が出ない")
            see(a, between.join(WRITTEN), "proofread-table", 0)
            need(not a.d.candidates(), "タブがあるのに、一覧が開いた")
            return between.join(WRITTEN)
        opened(a, WRITTEN, "proofread-table", between)
        for _ in range(3):
            fix_and_go(a, 0.5)
        finished(a, "proofread-table-done")
        need(a.settled() == between.join(FIXED), f"直した文: 期待 {between.join(FIXED)!r} / 実際 {a.text()!r}")
    return between.join(FIXED)


def proofread_far(a):
    """直す文が画面の外にあっても、見える所まで動いてから開く。文章を選んだときの色は、開いたら消える"""
    between = "" if a.whole else "\n"
    written = (WRITTEN[0], *WRITTEN[1:2] * (60 if a.whole else 30), WRITTEN[2])
    fixed = (FIXED[0], *written[1:-1], FIXED[2])

    def looked(at_top, picture):
        opened(a, written if at_top else fixed[:-1] + written[-1:], picture, between)
        if isinstance(a, Web):
            need(wait(lambda: a.state["marked"] == 0, 3), f"選んだときの色が残っている: {a.state['marked']} 字")
            # カーソルが見える所まで動くので、いちばん上に戻っても 2 画素ほどずれる。
            need(wait(lambda: (a.state["down"] < 20) == at_top, 3), f"開いた文が見えていない: {a.state['down']}")

    write_and_proofread(a, written, between)
    looked(True, "proofread-far-1")
    fix_and_go(a)
    looked(False, "proofread-far-2")
    fix_and_go(a)
    wait(lambda: not a.composing(), 60)  # まとめて開いたときは、AI が残りの文を見終えるまで、変換中のまま
    return between.join(fixed)


def proofread_style(a):
    """太字の混ざった文を校正しても、太字がそのまま残る"""
    if not isinstance(a, EdgeEditable):
        raise Skipped
    a.ime(False)
    for n, part in enumerate(("明日の", "会議", "には", "来れる", "と思います。")):
        if n:
            a.d.press("b", "ctrl")
        a.d.write(part)
    a.ime(True)
    a.select_all()
    a.d.press("convert")
    need(wait(a.d.candidates, 10), "一覧が開かない")
    shot(a.out / f"{a.name}-proofread-style.png")
    fix_and_go(a)
    want = "明日の<b>会議</b>には<b>来られる</b>と思います。"
    need(wait(lambda: a.state["html"] == want, 5), f"書式が変わった: {a.state['html']}")
    return "明日の会議には来られると思います。"


def click_row(a, window, row):
    """候補の一覧の上から row 番目(0 か 1)をクリックする。"""
    left, top, _, _ = a.d.rect(window)
    a.d.click(left + 40, top + (15, 40)[row])


def proofread_mouse(a):
    """校正の一覧の 2 番目(正しい形)をクリックしても直り、Enter で次へ移る"""
    write_and_proofread(a, WRITTEN)
    for n in range(3):
        opened(a, FIXED[:n + (n > 0)] + WRITTEN[n + (n > 0):], f"proofread-mouse-{n + 1}")
        click_row(a, a.d.candidates(), 1)
        time.sleep(0.4)
        a.d.press("enter", gap=0.4)
    finished(a, "proofread-mouse-done")
    return "".join(FIXED)


def proofread_nothing(a):
    """間違いのない文章を選んで変換キー: 字は変わらず、一覧も開かない。選び直しのできない長い 1 文(古い入力欄)でも、札で伝える"""
    write_and_proofread(a, FIXED)
    time.sleep(1)
    shot(a.out / f"{a.name}-proofread-nothing.png")
    need(not a.d.candidates(), "間違いがないのに一覧が開いた")
    if a.kind not in ("edit", "old", "richedit"):
        return "".join(FIXED)
    need(a.settled() == "".join(FIXED), "間違いがないのに、字が変わった")
    a.clear()
    write_and_proofread(a, (LONG,))
    need(wait(a.d.notice, 5), "長い 1 文で、札が出ない")
    shot(a.out / f"{a.name}-proofread-nothing-long.png")
    return LONG


def proofread_notice(a):
    """長い文章を全部選ぶと、選んだ所の頭は窓の外にある。それでも、札は窓の中の見える所に出る"""
    lines = FIXED[1:2] * 40
    write_and_proofread(a, lines, "\n")
    need(wait(a.d.notice, 3), "札が出ない")
    time.sleep(0.3)
    shot(a.out / f"{a.name}-proofread-notice.png")
    window, box = a.d.rect(a.hwnd), a.d.rect(a.d.notice() or need(False, "札がすぐに消えた"))
    need(window[0] - 20 <= box[0] and window[1] <= box[1] and box[3] <= window[3] + 80, f"札が窓の外に出た: 窓 {window}、札 {box}")
    return "\n".join(lines)


# AI が見つける変換の間違い(docs/adr/0111)。使い捨ての Windows では AI が動かないので、「機能は雨」「機能は雪」の「機能」だけを
# 見つける代わりのエンジン(engine_stub.rs)を使う。「ゆっくり」のある文は、調べるのに 3 秒かかる。
AI_WRITTEN = ("機能は雨だった。", "明日の会議には来れると思います。", "天気がよい。", "先週の機能は雪だった。")
AI_FIXED = ("昨日は雨だった。", "明日の会議には来られると思います。", "天気がよい。", "先週の昨日は雪だった。")
AI_SLOW = ("天気がよい。", "ゆっくり歩いた。", "先週の機能は雪だった。")
AI_LATER = ("明日の会議には来れると思います。", "ゆっくり歩いた。", "ゆっくり休んだ。", "先週の機能は雪だった。")
# 200 字を超える 1 文。AI は、100 字までに分けて調べる。古い入力欄では、長すぎて選び直しができない。
LONG = ("朝は早く起きて窓を開け、庭の花に水をやり、お茶を飲んでから、近くの公園まで歩いて行き、池のそばのベンチに座って、持ってきた本を読み、昼になる"
        "と家に戻って、家族と一緒に食事をして、午後は部屋の掃除をしたり、手紙を書いたり、古い写真を整理したりして、夕方には買い物に出かけ、夜は音楽を"
        "聞きながら料理を作り、食べ終わると皿を洗って、日記を書き、窓の外の月を見てから、明日の支度をして、部屋の明かりを消して、静かに眠った。")
# 漢字のない文。AI は調べないので、長い文章を早く調べ終える。
HIRAGANA = ("あさははやくおきてまどをあけ、にわのはなにみずをやり、おちゃをのんでから、ちかくのこうえんまであるいていき、いけのそばのベンチにすわって、もってきた"
            "ほんをよみ、ひるになるといえにもどって、かぞくといっしょにしょくじをして、ごごはへやのそうじをしたり、てがみをかいたりして、しずかにねむった。")


def proofread_ai(a):
    """校正: 言葉の間違いの文が先に開き、その後に、AI が見つけた変換の間違いの文が開く。前の文にも戻る(docs/adr/0111)"""
    write_and_proofread(a, AI_WRITTEN)
    # 全体を開くアプリでは、開いたときに AI が見つけていた所も、前から順に回る。
    states = (AI_WRITTEN, AI_WRITTEN[:1] + AI_FIXED[1:3] + AI_WRITTEN[3:], AI_FIXED[:3] + AI_WRITTEN[3:])
    for n, sentences in enumerate(states, 1):
        if a.whole:
            need(wait(a.d.candidates, 10), f"{n} つ目の一覧が開かない")
            shot(a.out / f"{a.name}-proofread-ai-{n}.png")
        else:
            opened(a, sentences, f"proofread-ai-{n}")
        fix_and_go(a)
    finished(a, "proofread-ai-done")
    return "".join(AI_FIXED)


def proofread_ai_wait(a):
    """AI が調べている間に Space と Enter を続けて押しても、選んだ文章は消えない。見つかったら開く"""
    if a.whole:  # 段落をまたいでいれば、開かずに、見つけた言葉を札で伝える
        write_and_proofread(a, AI_SLOW, "\n")
        time.sleep(5)
        see(a, "\n".join(AI_SLOW), "proofread-ai-lines", 0)
        need(a.d.notice() and not a.d.candidates(), "見つけた言葉が札に出ない")
        a.clear()
    between = "" if a.whole else "\n"
    write_and_proofread(a, AI_SLOW, between)
    time.sleep(1)
    for _ in range(3):
        a.d.press("space", gap=0.15)
        a.d.press("enter", gap=0.15)
    see(a, between.join(AI_SLOW), "proofread-ai-wait", 0)
    opened(a, AI_SLOW, "proofread-ai-found", between)
    fix_and_go(a, 0.2)
    finished(a, "proofread-ai-wait-done")
    return between.join(AI_SLOW[:2] + AI_FIXED[3:])


def proofread_ai_later(a):
    """言葉の間違いを直し終えても AI がまだ調べているときは、直した所で待ち、見つかったら続きを開く"""
    write_and_proofread(a, AI_LATER)
    opened(a, AI_LATER, "proofread-ai-later-1")
    fix_and_go(a, 0.2)
    need(wait(lambda: not a.d.candidates() and a.d.notice(), 4), "待っていることが札に出ない")
    opened(a, AI_FIXED[1:2] + AI_LATER[1:], "proofread-ai-later-2")
    fix_and_go(a, 0.2)
    finished(a, "proofread-ai-later-done")
    return "".join(AI_FIXED[1:2] + AI_LATER[1:3] + AI_FIXED[3:])


def proofread_ai_long(a):
    """2 万字を超える文章では、AI は、はじめの約 2 万字だけを調べ、そう札に出す。後ろの文は、書いたとおりに残る。200 字を超える文の中の
    間違いも見つける。欄の字数の上限を超えていれば、開かない(打ち直すと、選んだ字が消えて、もう入らない)"""
    if a.kind not in ("edit", "old"):
        raise Skipped
    box = text_box(a)
    before, after = ((LONG[:-1] + "、" + last, *[HIRAGANA] * 160, AI_WRITTEN[3]) for last in (AI_WRITTEN[3], AI_FIXED[3]))
    try:
        a.d.u.SendMessageW(box, 0x0C, 0, "\r\n".join(before))  # WM_SETTEXT
        a.ime(True)
        for limit, shown in ((100, a.d.notice), (1000000, a.d.candidates)):  # 欄の字数の上限
            a.d.u.SendMessageW(box, 0xC5, limit, 0)  # EM_SETLIMITTEXT
            a.select_all()
            a.d.press("convert")
            need(wait(shown, 20), f"上限 {limit}: 何も出ない")
            time.sleep(0.5)
            shot(a.out / f"{a.name}-proofread-ai-long-{limit}.png")
            need(limit > 100 or not a.d.candidates(), "上限を超えた欄で、一覧が開いた")
            need(a.d.text(box, 65536) == "\r\n".join(before), f"上限 {limit}: 直す前に、文が変わった")
        fix_and_go(a, 0.2)
        need(wait(a.d.notice, 20), "札が出ない")
        time.sleep(1)
        shot(a.out / f"{a.name}-proofread-ai-long-done.png")
        need(a.d.text(box, 65536) == "\r\n".join(after), f"直した文が違う: {a.d.text(box, 65536)[:40]!r}")
        need(not a.d.candidates(), "調べていないはずの文が開いた")
    finally:
        a.clear()
    return ""


def proofread_ai_stop(a):
    """AI が調べている間に Esc を押すと、そこで終わる。後から勝手に開かない"""
    write_and_proofread(a, AI_SLOW)
    time.sleep(1)
    a.d.press("esc", gap=0.4)
    shot(a.out / f"{a.name}-proofread-ai-stop.png")
    time.sleep(4)
    need(not a.d.candidates(), "やめたのに一覧が開いた")
    return "".join(AI_SLOW)


def proofread_ai_leave(a):
    """AI が調べている間にほかの所をクリックすると、札がすぐに消えて、そこで終わる。後から勝手に開かない"""
    write_and_proofread(a, AI_SLOW)
    need(wait(a.d.notice, 3), "札が出ない")
    a.d.click(*a.spot())
    need(wait(lambda: not a.d.notice(), 1), "ほかの所を選んだのに、札が残っている")
    time.sleep(4)
    need(not a.d.candidates(), "やめたのに一覧が開いた")
    return "".join(AI_SLOW)


def proofread_ai_away(a):
    """AI が調べている間に別の窓へ移ると、そこで終わる。移った先でも、戻ってからも、勝手に開かず、すぐに打てる"""
    write_and_proofread(a, AI_SLOW)
    need(wait(a.d.notice, 3), "札が出ない")
    a.other.focus()
    time.sleep(4)
    need(not a.d.candidates(), "別の窓に移ったのに一覧が開いた")
    need(a.other.text() == "", f"別の窓に文字が入った: {a.other.text()!r}")
    a.focus()
    time.sleep(1)
    need(not a.d.candidates(), "戻ったら一覧が開いた")
    a.d.press("end", "ctrl")
    a.d.type("hai")
    a.d.press("enter")
    return "".join(AI_SLOW) + "はい"


# でたらめに試すときの文と、字が変わってよい言葉。ほかの字は、何をしても変わらない。
MIXED = (*WRITTEN, *AI_WRITTEN, "「A社」に10,000円(税込)を払った。", "𠮷野家で、辛くて食べれないカレーが出た。")
MAY_CHANGE = {"来れる": "来られる", "汚名挽回": "汚名返上", "休まさせて": "休ませて", "食べれない": "食べられない", "機能": "昨日"}


def proofread_random(a):
    """校正の途中で、でたらめな順にキーを押し、一覧をクリックし、窓を移っても、間違いの言葉のほかの字は変わらない(20 回)"""
    rnd = random.Random(a.name)  # 外れたときに、同じ順でやり直せる
    pool = [s for s in MIXED if not isinstance(a, Old) or s == s.encode("cp932", "ignore").decode("cp932")]
    keys = ["space"] * 8 + ["enter"] * 5 + ["left", "right", "up", "down"] * 2 + ["tab", "home", "end", "f6", "back", "delete", "esc", "row", "row"]
    for turn in range(20):
        a.focus()
        a.clear()
        sentences = [*rnd.choices(pool, k=rnd.randint(0, 4)), rnd.choice((WRITTEN[0], *WRITTEN[2:]))]
        rnd.shuffle(sentences)
        between = "" if a.whole or a.kind == "own" else rnd.choice(("", "\n"))
        text, did = between.join(sentences), []
        write_and_proofread(a, sentences, between)
        need(wait(a.d.candidates, 10), f"{turn}: 一覧が開かない: {text!r}")
        for _ in range(rnd.randint(0, 12)):
            window = wait(a.d.candidates, 0.6)
            if not window:
                break
            did.append(rnd.choice(keys))
            if did[-1] == "row":
                click_row(a, window, rnd.randint(0, 1))
            else:
                a.d.press(did[-1], gap=rnd.choice((0.02, 0.1, 0.3)))
            if did[-1] in ("enter", "esc", "back", "delete"):  # ここで終わったら、次のキーは欄に届いてしまう
                time.sleep(0.4)
        did.append(rnd.choice(("esc", "type", "click", "away", "off")) if wait(a.d.candidates, 0.6) else "esc")
        if did[-1] == "type":
            a.d.type("hai")
            a.d.press("enter")
        elif did[-1] == "click":
            a.d.click(*a.spot())
            if a.kind == "richedit" and any(word in sentences[-1] for word in MAY_CHANGE):
                # 文章の終わりの文が開いていると、カーソルはその文の中に残り、変換が続く。ふつうの変換でも同じ。
                time.sleep(0.4)
                if a.d.candidates():
                    a.d.press("enter")
        elif did[-1] == "away":
            a.other.focus()
            time.sleep(0.5)
            a.focus()
        elif did[-1] == "off":
            a.ime(False)
        else:
            a.d.press("esc")
        words = re.split("(" + "|".join(MAY_CHANGE) + ")", text)
        form = "".join(f"(?:{word}|{MAY_CHANGE[word]})" if word in MAY_CHANGE else re.escape(word) for word in words)
        typed = did[-1] == "type"
        kept = lambda: ("はい" in a.text()) == typed and re.fullmatch(form, a.text().replace("はい", "", 1)) and not a.composing()
        message = lambda: f"{turn}: {did}: 元の文 {text!r} / 実際 {a.text()!r}"
        need(wait(kept, 5), message())
        time.sleep(0.3)  # 遅れて変わらないか
        need(kept(), message())
        need(not a.d.candidates(), f"終わったのに一覧が残っている: {message()}")
        need(a.other.text() == "", f"別の窓に文字が入った: {a.other.text()!r}: {message()}")
    return a.text()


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


def type_over_after_restart(a):
    """変換サーバーが立ち上がった直後の、待ちの長い変換でも、確定してすぐ選んで打った文字が置き換わる"""
    for n in (1, 2):
        subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
        time.sleep(0.5)
        a.ime(True)
        replace_all(a, 0, n)
        a.clear()
    return convert(a)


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


def kill_servers(seconds, when_ready=False):
    """seconds 秒の間、変換サーバーが始まるたびに、使えるようになる前に止める。when_ready なら、準備ができたとアプリに知らせた瞬間に止める。止めた数を返す。"""
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateToolhelp32Snapshot.restype = k.OpenProcess.restype = k.OpenEventW.restype = w.HANDLE
    k.Process32FirstW.argtypes = k.Process32NextW.argtypes = [w.HANDLE, ctypes.POINTER(_Process)]
    k.TerminateProcess.argtypes, k.CloseHandle.argtypes = [w.HANDLE, w.UINT], [w.HANDLE]
    k.OpenEventW.argtypes, k.WaitForSingleObject.argtypes = [w.DWORD, w.BOOL, w.LPCWSTR], [w.HANDLE, w.DWORD]
    # アプリが待つ知らせの名前(Mozc の src/ipc/named_event.cc と src/session/session_server.cc)。
    sid = subprocess.run(["whoami", "/user", "/fo", "csv", "/nh"], capture_output=True, text=True).stdout.strip().split('"')[-2]
    ready = f"Local\\Kotori.event.{sid}.session"
    found, killed, end = {}, set(), time.monotonic() + seconds

    def told():
        event = k.OpenEventW(0x00100000, False, ready)  # SYNCHRONIZE
        if not event:
            return False
        try:
            return k.WaitForSingleObject(event, 100) == 0
        finally:
            k.CloseHandle(event)  # 持ったままだと、次の起動が、鳴り終わった知らせを使ってしまう。

    while time.monotonic() < end:
        every = k.CreateToolhelp32Snapshot(2, 0)  # TH32CS_SNAPPROCESS
        one = _Process(size=ctypes.sizeof(_Process))
        more = k.Process32FirstW(every, ctypes.byref(one))
        while more:
            if one.name.lower() == "mozc_server.exe" and one.pid not in found:
                h = k.OpenProcess(1, False, one.pid)  # PROCESS_TERMINATE
                if h:
                    found[one.pid] = h
            more = k.Process32NextW(every, ctypes.byref(one))
        k.CloseHandle(every)
        alive = found.keys() - killed
        if alive and (not when_ready or not killed or told()):  # はじめに動いているものは、すぐに止める。
            for pid in alive:
                if k.TerminateProcess(found[pid], 1):
                    killed.add(pid)
        time.sleep(0.002)
    for h in found.values():
        k.CloseHandle(h)
    return len(killed)


def killed_while_starting(a):
    """変換サーバーが起動の途中で何度も止められても(更新の間に起きる)、アプリを開き直さずにまた変換できる"""
    return works_after_kills(a, 4)


def killed_when_ready(a):
    """変換サーバーが、準備ができたと知らせた瞬間に何度も止められても(更新の間に起きる)、アプリが固まらず、また変換できる"""
    return works_after_kills(a, 8, when_ready=True)


def works_after_kills(a, seconds, when_ready=False):
    killed = []
    killer = threading.Thread(target=lambda: killed.append(kill_servers(seconds, when_ready)))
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


def opens_list(a, seconds=1.5):
    """打って Space を 2 回押し、候補の窓が出るか。窓を出すプログラム(mozc_renderer.exe)が起動するところから見る。"""
    a.clear()
    a.ime(True)
    a.d.type("nihonngo")
    a.d.press("space", gap=0.4)
    a.d.press("space", gap=0.1)
    found = wait(a.d.candidates, seconds)
    a.clear()
    return bool(found)


def stop_window():
    subprocess.run(["taskkill", "/F", "/IM", "mozc_renderer.exe"], capture_output=True)
    time.sleep(0.5)


def comes_back(a, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if opens_list(a):
            return True
    return False


def window_restart(a):
    """候補の窓を出すプログラムが止まっても(新しい版を入れると起きる)、アプリを開き直さずに、10 秒以内にまた窓が出る"""
    need(opens_list(a, 8), "はじめから候補の窓が出ない")
    for n in range(2):  # 1 回目に起動し直すのがこのアプリなので、2 回目は、自分で起動したものが止まったときになる
        stop_window()
        need(comes_back(a, 10), f"{n + 1} 回目に止めた後、候補の窓が、もう出ない")
    return convert(a)


def window_replaced(a):
    """候補の窓を出すプログラムが入れ替えの途中で、起動できない間に打っても、済めば、アプリを開き直さずにまた窓が出る"""
    need(opens_list(a, 8), "はじめから候補の窓が出ない")
    program = next(p for p in (Path(r"C:\Program Files (x86)\Asteria\mozc_renderer.exe"), Path(r"C:\Program Files\Asteria\mozc_renderer.exe")) if p.exists())
    away = program.with_suffix(".away")
    stop_window()
    program.rename(away)
    try:
        for _ in range(2):
            opens_list(a)
    finally:
        away.rename(program)
    dialogs = error_dialogs(a.d)
    subprocess.run(["taskkill", "/F", "/IM", "mozc_tool.exe"], capture_output=True)
    a.focus()
    need(comes_back(a, 15), f"候補の窓が、もう出ない {dialogs}")
    need(not dialogs, f"エラーの窓が出た: {dialogs}")
    return convert(a)


# --- MultiType(docs/adr/0115)。切り替えずに、日本語と英語を打つ -----------------------------------

def mt_english(a):
    """英単語を打ち、Space で区切る。ローマ字としても読める語(home)も、英文の続きなら英語になる"""
    for word in ("I", "want", "to", "go", "home"):
        a.d.type(word)
        a.d.press("space", gap=0.3)
    return "I want to go home "


def mt_backspace(a):
    """英単語の途中を、BackSpace で 1 文字ずつ消して打ち直す"""
    a.d.type("google")
    for _ in range(2):
        a.d.press("back", gap=0.15)
    a.d.type("le")
    a.d.press("enter", gap=0.4)
    return "google"


def mt_mixed(a):
    """日本語の途中に英単語を打ち、変換せずに確定する"""
    a.d.type("atarasiiuserdesu")
    a.d.press("enter", gap=0.4)
    return "あたらしいuserです"


def mt_convert(a):
    """日本語の途中に英単語を打ち、変換する"""
    a.d.type("kinouhaGooglewotukatta")
    a.d.press("space", gap=1.5)
    a.d.press("enter", gap=0.4)
    return "昨日はGoogleを使った"


def mt_capital(a):
    """ローマ字としても読める英単語を大文字から打ち、変換する"""
    a.d.type("Tokyoniiku")
    a.d.press("space", gap=1.5)
    a.d.press("enter", gap=0.4)
    return "Tokyoに行く"


def mt_japanese_then_english(a):
    """日本語を確定した後に、続けて英文を打つ"""
    a.d.type("kyouha")
    a.d.press("enter", gap=0.4)
    for word in ("github", "actions"):
        a.d.type(word)
        a.d.press("space", gap=0.4)
        if word == "github":  # 日本語の続きの英単語は、Space で変換する
            a.d.press("enter", gap=0.4)
            a.d.press("space", gap=0.4)
    return "きょうはGitHub actions "


def mt_stays_off(a):
    """半角/全角で切ったら、別のアプリへ行って戻っても、切れたまま"""
    a.d.press("kanji", gap=0.4)
    a.d.type("abc")
    a.other.focus()
    a.focus()
    a.d.press("end", "ctrl")
    a.d.type("xyz")
    a.flush()
    wait(lambda: a.text() == "abcxyz", 3)
    got = a.text()
    a.ime(True)
    need(got == "abcxyz", f"戻ったら入力モードが変わっていた: {got!r}")
    return "abcxyz"


def mt_command(a):
    """コマンドの窓で、打ったとおりに入る。半角/全角を押せば日本語も打てる"""
    a.ime(False)
    a.d.type("git status")
    a.flush()
    a.d.press("hankaku", gap=0.4)
    a.d.type("kana")
    a.d.press("enter", gap=0.4)
    a.flush()
    a.d.press("hankaku", gap=0.4)
    a.d.type("ls")
    a.flush()
    # 英語キーボードの Alt+` は Windows が受け取り、オフとオンを切り替える。オンにしたときに日本語になる。
    for _ in range(2):
        a.d.press("kanji", gap=0.4)
    a.d.type("neko")
    a.d.press("enter", gap=0.4)
    return "git statusかなlsねこ"


def mt_code(a):
    """プログラムの行では打ったとおりに入り、コメントの中では日本語になる"""
    a.ime(False)
    a.d.type("let x = 1; // kyou")
    a.d.press("enter", gap=0.6)
    return "let x = 1; // きょう"


def mt_code_string(a):
    """文字列の中では日本語になり、閉じた後は打ったとおりに入る"""
    a.ime(False)
    a.d.type("f('ai")
    a.d.press("enter", gap=0.6)
    a.d.type("', b)")
    return "f('あい', b)"


def mt_code_toggle(a):
    """プログラムの行でも、半角/全角を押せば日本語を打て、もう一度押せば戻る"""
    # 日本語キーボードの 半角/全角 が出す番号。Alt と一緒に押したときの VK_KANJI は、VS Code では Windows が受け取り、IME に渡さない。
    a.ime(False)
    a.d.type("ab ")
    a.d.press("hankaku", gap=0.4)
    a.d.type("ai")
    a.d.press("enter", gap=0.6)
    a.d.press("hankaku", gap=0.4)
    a.d.type(" cd")
    return "ab あい cd"


def mt_password(a):
    """パスワード欄では、打ったとおりに入る"""
    a.d.type("kanaHello1")
    return "kanaHello1"


def opens_ready(a, folder):
    """アプリを開いてすぐ、何も切り替えずに打つ"""
    seen = None
    for _ in range(10):
        a.d.type("kana")
        a.d.press("enter", gap=0.6)
        a.flush()
        seen = a.settled(0.3)
        a.clear()
        if seen.rstrip("\n") == a.first:  # プログラムの行では、Enter もそのまま入る
            return {"case": "opens_ready", "about": opens_ready.__doc__, "attempts": [{"ok": True, "seconds": 1}], "result": "ok"}
        time.sleep(1)
    shot(folder / f"{a.name}-opens_ready-0.png")
    return {"case": "opens_ready", "about": opens_ready.__doc__, "result": "fail",
            "attempts": [{"ok": False, "seconds": 10, "error": f"期待 {a.first!r} / 実際 {seen!r}"}]}


def add_config(data):
    """設定に書き足す(後に書いたものが勝つ)。変換サーバーは、次に使うときに読み直す。"""
    config = asteria_paths.profile_dir() / "config1.db"
    config.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
    time.sleep(0.5)
    with config.open("ab") as f:
        f.write(data)


MULTITYPE_ON = b"\x80\x0f\x01"  # asteria_switchless(240 番)を真に


def turn_on_multitype():
    # 打ち始めは「ひらがな」(asteria_multi_type_start、244 番)。「ローマ字」では短い言葉が英字のまま残るので、letters_first で別に見る。
    add_config(MULTITYPE_ON + b"\xa0\x0f\x01")


# --- 好きなキーの割り当て(docs/adr/0121) ------------------------------------------------------

def key_bindings(**actions):
    """asteria_key_bindings(245 番)。働きは 0 切り替える、1 オン、2 オフ、4 外す。"""
    out = b""
    for key, action in actions.items():
        name = key.encode()
        one = b"\x0a" + bytes([len(name)]) + name + b"\x10" + bytes([action])
        out += b"\xaa\x0f" + bytes([len(one)]) + one
    return out


def off_and_on(a, off, on):
    off()
    a.d.type("abc", gap=0.03)  # 大文字の固定が残っていれば「ABC」になる
    on()
    a.d.type("kana")
    a.d.press("enter", gap=0.4)
    return "abcかな"


def caps_toggles(a):
    """CapsLock で切って、戻す。大文字の固定は残らない"""
    return off_and_on(a, lambda: a.d.press("caps", gap=0.4), lambda: a.d.press("caps", gap=0.4))


def caps_then_type(a):
    """CapsLock のすぐ後に打つ"""
    return off_and_on(a, lambda: a.d.press("caps", gap=0.08), lambda: a.d.press("caps", gap=0.08))


def caps_by_hand(a):
    """手で押すように、少しの間だけ CapsLock を押す"""
    def tap():
        a.d.send(a.d.key(VK["caps"], False))
        time.sleep(0.09)
        a.d.send(a.d.key(VK["caps"], True))
        time.sleep(0.15)
    return off_and_on(a, tap, tap)


def caps_held(a):
    """CapsLock を押し続けても、切り替わるのは 1 回だけ"""
    def hold():
        for i in range(10):
            a.d.send(a.d.key(VK["caps"], False))
            time.sleep(0.4 if i == 0 else 0.04)
        a.d.send(a.d.key(VK["caps"], True))
        time.sleep(0.4)
    return off_and_on(a, hold, hold)


def eisu_toggles(a):
    """日本語キーボードの CapsLock(英数キーとして届く)で切って、戻す"""
    return off_and_on(a, lambda: a.d.press("eisu", gap=0.4), lambda: a.d.press("eisu", gap=0.4))


def fixed_keys(a):
    """無変換は何度押してもオフ、変換は何度押してもオン"""
    return off_and_on(a, lambda: [a.d.press("muhenkan", gap=0.3) for _ in range(3)],
                      lambda: [a.d.press("convert", gap=0.3) for _ in range(3)])


def removed_key(a):
    """外した半角/全角では、切り替わらない"""
    a.d.press("hankaku", gap=0.4)
    a.d.type("kana")
    a.d.press("enter", gap=0.4)
    return "かな"


KEYS = [caps_toggles, caps_then_type, caps_by_hand, caps_held, eisu_toggles, fixed_keys, removed_key]


def with_config(desk, out, name, data, apps, run):
    """設定を書いてから、アプリごとに `run` を動かし、1 つの表にまとめる。設定は元に戻す。"""
    config = asteria_paths.profile_dir() / "config1.db"
    before = config.read_bytes() if config.exists() else b""
    result = {"app": name, "cases": []}
    add_config(data)
    try:
        for app in apps:
            print(f" {name}: {app}", flush=True)
            got = run(app)
            if got.get("error") == "窓が出ない":  # 試験の PC が混んでいて、開くのが遅れた
                got = run(app)
            if got.get("error"):
                result["error"] = f"{app}: {got['error']}"
            result["cases"] += [dict(c, case=f"{app}_{c['case']}") for c in got["cases"]]
    finally:
        subprocess.run(["taskkill", "/F", "/IM", "mozc_server.exe"], capture_output=True)
        time.sleep(0.5)
        config.write_bytes(before)
    return result


def chosen_keys(desk, out):
    """利用者が選んだキーで、オンとオフを切り替える。"""
    data = key_bindings(**{"CapsLock": 0, "Henkan": 1, "Muhenkan": 2, "Hankaku/Zenkaku": 4})
    return with_config(desk, out, "chosen_keys", data, ("edit", "notepad", "wpf", "edge", "console"),
                       lambda app: run_app(app, desk, out, KEYS))


# --- MultiType の打ち始めが「ローマ字」(docs/adr/0120) -----------------------------------------

def lf_english(a):
    """英単語だけを打つ"""
    a.d.type("make")
    a.d.press("enter", gap=0.4)
    return "make"


def lf_japanese(a):
    """日本語の文を打つ"""
    a.d.type("kyouhaiitenkidesune")
    a.d.press("space", gap=1.5)
    a.d.press("enter", gap=0.4)
    return "今日はいい天気ですね"


def lf_short_word(a):
    """英字のまま見えている短い言葉も、Space で漢字になる"""
    a.d.type("neko")
    a.d.press("space", gap=1.5)
    a.d.press("enter", gap=0.4)
    return "猫"


def letters_first(desk, out):
    """MultiType を、打ち始めが「ローマ字」(はじめの設定)で使う。"""
    def run(app):
        return run_app(app, desk, out, [lf_english, lf_japanese, lf_short_word, mt_english, mt_mixed, mt_convert], warm=("kyouhaiitenkidesune", "きょうはいいてんきですね"))
    return with_config(desk, out, "letters_first", MULTITYPE_ON + b"\xa0\x0f\x00", ("edit", "edge"), run)


MULTITYPE = [mt_english, mt_backspace, mt_mixed, mt_convert, mt_capital, mt_japanese_then_english, mt_stays_off]
MULTITYPE_ONLY = [mt_command, mt_code, mt_code_string, mt_code_toggle, mt_password]  # 決まったアプリだけで試す

# 最後まで試せたが、外れた操作があったときの終了コード(道具が途中で止まったときの 1 と分ける)。
OUT_OF_ORDER = 3
CASES = [convert, at_once, enter_twice, enter_twice_by_hand, edit_after_commit, type_over, off_at_once,
         switched_off_at_once, switched_off_while_typing, type_on_at_once, space_twice, space_twice_newline, cancel_at_once, fast_typing, go_on_typing,
         backspace, cancel, pick_with_keys, pick_with_mouse, leave_and_return, leave_with_caret_back, click_while_typing, latin_and_back,
         toggle_key, reconvert, reconvert_by_app, reconvert_from_off, reconvert_cancel, reconvert_leave, reconvert_sentence, long_sentence,
         space_through_sentence, focus_mark, window_below_lines,
         katakana_key, tab_prediction, tab_at_once, tab_escape, window_while_waiting, slow_pc, mistake_notice, mistake_tab, mistake_left, proofread,
         proofread_by_app, proofread_by_menu, proofread_whole, proofread_from_off, proofread_fast, proofread_full, proofread_cancel, proofread_type_on,
         proofread_leave, proofread_click_on, proofread_other_box, proofread_part, proofread_lines, proofread_table, proofread_far, proofread_style,
         proofread_mouse, proofread_nothing, proofread_notice, click_back, mode_per_app]
AI_CASES = [proofread_ai, proofread_ai_wait, proofread_ai_later, proofread_ai_long, proofread_ai_stop, proofread_ai_leave, proofread_ai_away]  # 代わりのエンジン(--engine)を入れたときだけ試す
LONG_CASES = [proofread_random]  # 1 つのアプリに 2〜3 分かかるので、--cases で名前を挙げたときだけ試す
LAST = [window_restart, window_replaced, server_restart, type_over_after_restart, fixed_from_start, killed_while_starting, killed_when_ready]  # 変換サーバーや候補の窓を止めるので、最後に試す
MULTITYPE_APPS = dict(vscode_program=VSCodeProgram, terminal=Terminal, edge_password=EdgePassword)
APPS = dict(**MULTITYPE_APPS, notepad=Notepad, edit=Host, richedit=Host, wpf=Wpf, edge=Edge, edge_editable=EdgeEditable, edge_model=EdgeModel,
            chrome=Chrome, chrome_dark=ChromeDark, firefox=Firefox, firefox_dark=FirefoxDark, firefox_model=FirefoxModel, vscode=VSCode,
            console=Console, pair=Pair, old=Old, own=Own, edit32=in_32_bits(Host), wpf32=in_32_bits(Wpf), old32=in_32_bits(Old))


# --- 動かす -----------------------------------------------------------------------------------

def run(cmd, ok=(0,), **kw):
    p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", **kw)
    if p.returncode not in ok:
        raise RuntimeError(f"終了コード {p.returncode}: {cmd[0]}\n{p.stdout}{p.stderr}")
    return p.stdout


def tasklist(*args):
    out = run(["tasklist", *args, "/FO", "CSV", "/NH"])
    return [line.strip('"').split('","') for line in out.splitlines() if line.startswith('"')]


def modules(pid):
    """プロセスが読み込んだ部品の名前。tasklist /M は、64 ビットの側から 32 ビットのアプリの部品を見せない。"""
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.OpenProcess.restype = w.HANDLE
    k.K32EnumProcessModulesEx.argtypes = [w.HANDLE, ctypes.c_void_p, w.DWORD, ctypes.c_void_p, w.DWORD]
    k.K32GetModuleBaseNameW.argtypes = [w.HANDLE, w.HMODULE, w.LPWSTR, w.DWORD]
    k.CloseHandle.argtypes = [w.HANDLE]
    process = k.OpenProcess(0x410, False, pid)  # PROCESS_QUERY_INFORMATION | PROCESS_VM_READ
    if not process:
        return []
    try:
        handles, size, name = (w.HMODULE * 4096)(), w.DWORD(), ctypes.create_unicode_buffer(260)
        if not k.K32EnumProcessModulesEx(process, handles, ctypes.sizeof(handles), ctypes.byref(size), 3):  # LIST_MODULES_ALL
            return []
        return [name.value.lower() for h in handles[: size.value // ctypes.sizeof(w.HMODULE)] if k.K32GetModuleBaseNameW(process, h, name, 260)]
    finally:
        k.CloseHandle(process)


def shot(path):
    with contextlib.suppress(Exception):
        from PIL import ImageGrab
        ImageGrab.grab().save(path)


def asteria_pids():
    return {r[0]: r[1] for r in tasklist() if r[0].lower() in ("mozc_server.exe", "mozc_renderer.exe")}


def crashes():
    """Asteria のプログラムが落ちた記録(Windows のイベントログ)。落ちた時刻、プログラム、部品、場所、種類。"""
    script = ("Get-WinEvent -FilterHashtable @{LogName='Application'; ProviderName='Application Error'; Id=1000} -ErrorAction SilentlyContinue |"
              " Sort-Object TimeCreated | ForEach-Object { $p = $_.Properties.Value;"
              " '{0:HH:mm:ss} {1} {2} +0x{3} 0x{4}' -f $_.TimeCreated, $p[0], $p[3], $p[7], $p[6] }")
    return [x for x in run(["powershell", "-NoProfile", "-Command", script], ok=(0, 1)).splitlines() if "mozc_" in x]


def dump_if_stuck(a, path):
    """アプリの窓が 1 秒返事をしなければ、アプリと変換サーバーの今の中身を書き出す(どこで待っているかを、後で調べるため)。"""
    answer = ctypes.c_size_t()
    if a.d.u.SendMessageTimeoutW(w.HWND(a.hwnd), 0, 0, 0, 0x2, 1000, ctypes.byref(answer)):  # WM_NULL、SMTO_ABORTIFHUNG
        return False
    k, h = ctypes.WinDLL("kernel32"), ctypes.WinDLL("dbghelp")
    k.OpenProcess.restype = ctypes.c_void_p
    pids = {"app": a.d.pid(a.hwnd), "server": asteria_pids().get("mozc_server.exe", 0)}
    for name, pid in pids.items():
        process = k.OpenProcess(0x1F0FFF, False, int(pid))
        if process:
            with open(f"{path}-{name}.dmp", "wb") as f:
                h.MiniDumpWriteDump(ctypes.c_void_p(process), int(pid), ctypes.c_void_p(msvcrt.get_osfhandle(f.fileno())), 0, None, None, None)
            k.CloseHandle(ctypes.c_void_p(process))
    return True


def ime_ready(a, keys="kana", want="かな"):
    """日本語入力をオンにし、サーバーが立ち上がって、打った言葉がかなで入るまで待つ。"""
    seen = None
    for _ in range(12):
        a.ime(True)
        a.d.type(keys)
        a.d.press("enter", gap=0.6)
        a.flush()
        seen = a.settled(0.3)
        a.clear()
        if seen == want:
            return
        time.sleep(1)
    raise Failed(f"日本語入力にならない: {seen!r}")


def run_case(a, case, folder, tries):
    """1 回で通れば終わり。外れたら tries 回まで試し、いつも外れるのか、たまに外れるのかを分ける。"""
    row = {"case": case.__name__, "about": case.__doc__, "attempts": []}
    for attempt in range(tries):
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
            if dump_if_stuck(a, folder / "dumps" / f"{a.name}-{case.__name__}-{attempt}"):
                error += "(窓が固まっている)"
            row["attempts"].append({"ok": False, "error": error, "log": getattr(a, "state", {}).get("log")})
        row["attempts"][-1]["seconds"] = round(time.monotonic() - started, 1)
        if attempt == 0 and row["attempts"][0]["ok"]:
            break
    ok = sum(t["ok"] for t in row["attempts"])
    row["result"] = "ok" if ok == len(row["attempts"]) else "flaky" if ok else "fail"
    return row


def run_app(name, desk, out, cases, tries=3, multitype=False, warm=()):
    result = {"app": name, "cases": []}
    a = APPS[name](desk, out, name, 0)
    kind = "edit" if name == "notepad" else "notepad"
    if not shutil.which("notepad.exe"):  # Windows Sandbox にはメモ帳がない
        kind = "richedit" if name == "edit" else "edit"
    a.other = APPS[kind](desk, out, kind, 380)  # 移る先の、もう 1 つの窓
    try:
        a.other.start()
        ime_ready(a.other, *warm)
        a.start()
        if a.reopened:
            result["reopened"] = a.reopened
        if multitype:
            result["cases"].append(opens_ready(a, out))
        if a.first == "かな" or not a.only:
            ime_ready(a, *warm)
        loaded = tasklist("/M", "mozc_tip64*")
        # コマンドの窓は、窓の持ち主として中で動くプログラムを返す。部品を読み込むのは、窓を描く conhost.exe のほう。
        result["tip_loaded"] = (any(r[0].lower() == "conhost.exe" for r in loaded) if name == "console"
                                else any(m.startswith("mozc_tip32" if name.endswith("32") else "mozc_tip64") for m in modules(desk.pid(a.hwnd))))
        before = asteria_pids()
        cases = [c for c in cases if not c.__name__.startswith(a.skip) and (c.__name__ in a.only if a.only else c not in MULTITYPE_ONLY or c.__name__ in a.also)]
        for case in [c for c in cases if c not in LAST]:
            row = run_case(a, case, out, tries)
            if row is None:
                continue
            result["cases"].append(row)
            errors = [t["error"] for t in row["attempts"] if not t["ok"]]
            print(f"  {name:14}{row['case']:20}{row['result']:6}{errors[0] if errors else ''}", flush=True)
        after = asteria_pids()
        result["restarted"] = sorted(k for k in before if after.get(k) != before[k])
        if result["restarted"]:
            result["crashes"] = crashes()
            print(f"  {name}: 途中で入れ替わった {result['restarted']} {result['crashes']}", flush=True)
        for case in [c for c in cases if c in LAST]:
            result["cases"].append(run_case(a, case, out, tries))
            print(f"  {name:14}{case.__name__:20}{result['cases'][-1]['result']}", flush=True)
    except Skipped as e:
        print(f"  {name}: 試さない: {e}", flush=True)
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


def explorer_rename(desk, out, tries=3):
    """エクスプローラーで名前を変える。Enter 1 回目で文字、2 回目で名前が決まる。"""
    rows = []
    folder = Path(tempfile.mkdtemp()) / f"asteria-rename-{os.getpid()}"
    folder.mkdir()
    subprocess.run(["explorer.exe", str(folder)])
    hwnd = wait(lambda: next((h for h in desk.windows() if desk.cls(h) == "CabinetWClass" and folder.name in desk.text(h)), None), 30, 0.2)
    need(hwnd, "エクスプローラーの窓が出ない")
    desk.u.MoveWindow(hwnd, 0, 0, 900, 500, True)
    time.sleep(3)  # 窓が出た直後は、一覧を選ぶキーを受け取らず、名前の変更が始まらないことがある(2026-12-30)。
    for name, keys, want in (("rename_convert", "nihonngo", "日本語"), ("rename_fast", "toukyou", "東京"), ("rename_cancel", "nihonngo", "a")):
        got = []
        for attempt in range(tries):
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


def support_window(desk, out):
    """使い方のふりかえりと応援のお願いの窓(docs/adr/0113)。出方・フォーカス・全画面・ボタンを、入れた製品のまま見る。"""
    ini = asteria_paths.profile_dir() / "support-reminder.ini"
    tool = asteria_paths.install_dir() / "mozc_tool.exe"
    # 変換サーバーが書く使い方の数字と同じ形。書き直されないように、サーバーを止めてから置く。
    usage = "".join(f"{k}={v}\n" for k, v in dict(total_conversions=15298, total_first_kept=14951, total_wait_count=16144,
                                                  total_wait_ms=1148507).items())

    def window():
        return next((h for h in desk.windows() if desk.text(h) == "Asteria のふりかえり" and desk.u.IsWindowVisible(h)), None)

    def saved(key):
        lines = ini.read_text(encoding="utf-8").splitlines() if ini.exists() else []
        return next((x.partition("=")[2] for x in lines if x.startswith(key + "=")), None)

    def begin():
        for name in ("mozc_tool.exe", "mozc_server.exe"):
            subprocess.run(["taskkill", "/F", "/IM", name], capture_output=True)
        time.sleep(1)
        ini.parent.mkdir(parents=True, exist_ok=True)
        ini.write_text("[General]\nnext_prompt_utc=1\n", encoding="utf-8")  # 前の版から使っている人
        (ini.parent / "asteria_usage.txt").write_text(usage, encoding="utf-8")
        host.focus()
        host.clear()
        started = time.monotonic()
        subprocess.Popen([str(tool), "--mode=support_reminder"])
        need(wait(window, 120, 0.5), f"窓が出ない(設定: {ini.read_text(encoding='utf-8')!r})")
        time.sleep(1)
        return time.monotonic() - started

    def press(from_right, from_bottom):
        _, _, right, bottom = desk.rect(window())
        desk.click(right - from_right, bottom - from_bottom)

    def shown_without_focus():
        seconds = begin()
        shot(out / "support-shown.png")
        left, top, right, bottom = desk.rect(window())
        print(f"    出るまで {seconds:.0f} 秒、窓 {(left, top, right, bottom)}", flush=True)
        need(desk.u.GetForegroundWindow() == host.hwnd, "窓が前面を奪った")
        host.ime(True)
        desk.type("kana")
        desk.press("enter", gap=0.6)
        need(wait(lambda: host.text() == "かな", 5), f"窓が出ている間に打った文字: {host.text()!r}")
        need(window(), "打ったら窓が消えた")

    def hidden_in_full_screen():
        edge = next(p for p in Edge.paths if Path(p).is_file())
        profile = tempfile.mkdtemp()
        full = subprocess.Popen([edge, f"--user-data-dir={profile}", "--no-first-run", "--kiosk", "about:blank", "--edge-kiosk-type=fullscreen"])
        try:
            hidden = wait(lambda: not window(), 30, 0.5)
            shot(out / "support-fullscreen.png")
            state, front = ctypes.c_int(), desk.u.GetForegroundWindow()
            ctypes.windll.shell32.SHQueryUserNotificationState(ctypes.byref(state))
            print(f"    前面 {desk.text(front)!r} {desk.rect(front)}、Windows の答え {state.value}", flush=True)
            need(hidden, f"全画面のアプリの上に残っている(Windows の答え {state.value})")
        finally:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(full.pid)], capture_output=True)
            subprocess.run(["taskkill", "/F", "/IM", "msedge.exe"], capture_output=True)
        need(wait(window, 20, 0.5), "全画面が終わっても戻らない")

    def stop_is_kept():
        left, _, right, _ = desk.rect(window())
        press((right - left) // 2, 41)  # 今後は表示しない
        need(wait(lambda: not window(), 5), "「今後は表示しない」を押しても消えない")
        need(wait(lambda: saved("disabled") == "true", 5), f"止めたことが残っていない: {saved('disabled')!r}")

    def support_opens_page():
        begin()
        left, _, right, bottom = desk.rect(window())
        press(right - left - 90, 92)  # 応援する
        need(wait(lambda: not window(), 10), "「応援する」を押しても消えない")
        days = (int(saved("next_prompt_utc")) - time.time()) / 86400
        need(89 < days < 91, f"次は 90 日後のはず: {days:.1f} 日後")
        time.sleep(4)
        shot(out / "support-page.png")

    host = Host(desk, out, "edit", 0)
    rows = []
    try:
        host.start()
        ime_ready(host)
        for case in (shown_without_focus, hidden_in_full_screen, stop_is_kept, support_opens_page):
            error = None
            try:
                case()
            except Failed as e:
                error = str(e)
                shot(out / f"support-{case.__name__}.png")
            rows.append({"case": case.__name__, "about": "応援のお願いの窓", "result": "fail" if error else "ok",
                         "attempts": [{"ok": not error, "error": error}]})
            print(f"  {'support':14}{case.__name__:24}{rows[-1]['result']:6}{error or ''}", flush=True)
    finally:
        host.close()
    return {"app": "support", "cases": rows}


SPECIAL = dict(excel_like=lambda desk, out: excel_like(out), explorer=explorer_rename, support=support_window,
               chosen_keys=chosen_keys, letters_first=letters_first)


def report(results):
    mark = {"ok": "○", "flaky": "△", "fail": "×"}
    apps = [r for r in results if r["app"] not in SPECIAL]
    lines = ["# アプリの表", "", "○ 通った、△ たまに外れる、× いつも外れる、空欄 試していない", ""]
    if apps:
        lines += ["| 操作 | " + " | ".join(r["app"] for r in apps) + " |", "| --- |" + " --- |" * len(apps)]
        for c in [opens_ready, *MULTITYPE, *MULTITYPE_ONLY, *CASES, *LAST]:
            cells = [next((mark[x["result"]] for x in r["cases"] if x["case"] == c.__name__), "") for r in apps]
            if not any(cells):
                continue
            lines.append(f"| {c.__doc__}({c.__name__}) | " + " | ".join(cells) + " |")
    lines += [f"\n- {r['app']}: " + "、".join(f"{c['case']} {mark[c['result']]}" for c in r["cases"]) for r in results if r not in apps]
    lines += ["", "## 外れ", ""]
    for r in results:
        if r.get("error"):
            lines.append(f"- {r['app']}: 続けられない — {r['error']}")
        if r.get("restarted"):
            lines.append(f"- {r['app']}: 途中で入れ替わったプロセス {r['restarted']}(落ちた記録: {'、'.join(r['crashes']) or 'なし'})")
        if r.get("reopened"):
            lines.append(f"- {r['app']}: はじめは開かず、開き直した — {r['reopened']}")
        if r.get("tip_loaded") is False:
            lines.append(f"- {r['app']}: Asteria の部品が読み込まれていない")
        lines += [f"- {r['app']} {c['case']}: {t['error']}" for c in r["cases"] for t in c["attempts"] if not t["ok"]]
    return "\n".join(lines) + "\n"


def failed(r):
    return bool(r.get("error") or r.get("restarted") or r.get("tip_loaded") is False or
                any(c["result"] != "ok" for c in r["cases"]))


def prepare(msi, out):
    bench = ROOT / "eval" / "imebench"

    def build(source, exe, bits=64, target="winexe"):
        net = Path(os.environ["WINDIR"]) / ("Microsoft.NET/Framework64" if bits == 64 else "Microsoft.NET/Framework") / "v4.0.30319"
        wpf = [f"/r:{net / 'WPF' / n}" for n in ("PresentationFramework.dll", "PresentationCore.dll", "WindowsBase.dll")]
        run([str(net / "csc.exe"), "/nologo", f"/platform:{'x64' if bits == 64 else 'x86'}", f"/target:{target}", "/r:System.Windows.Forms.dll",
             "/r:System.Drawing.dll", *wpf, "/r:System.Xaml.dll", f"/out:{out / exe}", str(bench / source)])

    build("AppHosts.cs", "AppHosts.exe")
    build("AppHosts.cs", "AppHosts32.exe", bits=32)
    build("AppHosts.cs", "ConsoleHost.exe", target="exe")
    build("ExcelLikeProbe.cs", "ExcelLikeProbe.exe")
    # 変換サーバーが落ちたら、どこで落ちたかを調べられるように、Windows に中身を書き出させる。CPU によって使う部品が違うので、名前も残す。
    dumps = out / "dumps"
    dumps.mkdir(exist_ok=True)
    run(["icacls", str(dumps), "/grant", "*S-1-1-0:(OI)(CI)F", "/setintegritylevel", "(OI)(CI)low"])
    key = r"HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\mozc_server.exe"
    for value in (("DumpFolder", "REG_EXPAND_SZ", str(dumps)), ("DumpType", "REG_DWORD", "1"), ("DumpCount", "REG_DWORD", "3")):
        run(["reg", "add", key, "/v", value[0], "/t", value[1], "/d", value[2], "/f"])
    print("CPU:", os.environ.get("PROCESSOR_IDENTIFIER"), run(["powershell", "-NoProfile", "-Command", "(Get-CimInstance Win32_Processor).Name"]).strip(), flush=True)
    for one in msi:
        print(f"導入: {one}", flush=True)
        run(["msiexec", "/i", str(one), "/qn", "/norestart", "/L*v", str(out / f"install-{one.stem}.log")], ok=(0, 3010),
            timeout=900)
    # 新しく開くアプリの入力方式を Asteria にする(利用者が既定にしたのと同じ)。
    run(["powershell", "-NoProfile", "-Command",
         f"$l = New-WinUserLanguageList ja-JP; $l[0].InputMethodTips.Clear(); $l[0].InputMethodTips.Add('{TIP}');"
         f"Set-WinUserLanguageList $l -Force; Set-WinDefaultInputMethodOverride -InputTip '{TIP}'"])
    run([str(out / "AppHosts.exe"), "activate"])


def install_engine(dll):
    """導入したエンジンを、代わりのエンジン(engine_stub.rs)に替える。変換サーバーは、場所を変える環境変数を使わない。"""
    folder = next(p.parent for p in (Path(r"C:\Program Files (x86)\Asteria\mozc_server.exe"), Path(r"C:\Program Files\Asteria\mozc_server.exe")) if p.exists())
    run(["taskkill", "/F", "/IM", "mozc_server.exe"], ok=(0, 128))
    for wait in range(20):
        try:
            shutil.copyfile(dll, folder / "asteria_engine.dll")
            break
        except PermissionError:  # 止めたサーバーが、まだ放していない
            time.sleep(0.5)
    else:
        raise RuntimeError("代わりのエンジンを置けない")
    # GPU のない PC でエンジンを使うかは、mitsume の部品があるかで決まる。代わりのエンジンは中身を読まない。
    for part in (folder / "mitsume_ggml.dll", folder / "mitsume" / "lexicon.dict"):
        part.parent.mkdir(exist_ok=True)
        if not part.exists():
            part.write_bytes(b"")
    print(f"代わりのエンジン: {folder / 'asteria_engine.dll'}", flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--msi", type=Path, nargs="+", default=[], help="順に入れてから試す。付けなければ、入っているものを試す")
    ap.add_argument("--engine", type=Path, help="AI の代わりに使うエンジン(engine_stub.dll)。校正の AI の項目も試す")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--apps", default=",".join([*(n for n in APPS if n not in MULTITYPE_APPS), *SPECIAL]))
    ap.add_argument("--multitype", action="store_true", help="MultiType をオンにして、その操作も試す")
    ap.add_argument("--cases", default="", help="打つ操作(付けなければ全部)。同じものを並べると、その回数だけ打つ")
    ap.add_argument("--tries", type=int, default=3, help="外れた操作を試す回数。道具が最後まで動くかだけを見るときは 1")
    args = ap.parse_args()
    if not disposable():
        raise SystemExit("キーとマウスを送るので、使い捨ての Windows(GitHub Actions・Windows Sandbox)でだけ動かす")
    os.environ["ASTERIA_DISPOSABLE_WINDOWS"] = "1"
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    prepare([m.resolve() for m in args.msi], out)
    if args.engine:
        install_engine(args.engine.resolve())
    if args.multitype:
        turn_on_multitype()
    desk = Desk()
    shot(out / "desktop.png")
    named = {c.__name__: c for c in [*CASES, *AI_CASES, *LAST, *MULTITYPE, *MULTITYPE_ONLY, *LONG_CASES]}
    cases = [named[n] for n in args.cases.split(",")] if args.cases else [*(MULTITYPE + MULTITYPE_ONLY if args.multitype else []), *CASES, *(AI_CASES if args.engine else []), *LAST]  # 同じ操作を並べれば、その回数だけ打つ(まれな外れを探すとき)。
    results = []
    for name in args.apps.split(","):
        started = time.monotonic()
        try:
            results.append(SPECIAL[name](desk, out) if name in SPECIAL else run_app(name, desk, out, cases, args.tries, args.multitype))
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
