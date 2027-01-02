#!/usr/bin/env python3
"""Mac の更新役(asteria_updater)の流れを、本物の配る場所と鍵を使わずに試す(docs/adr/0145)。

試しの鍵をその場で作り、試すための exe(--features test-source)に、http://localhost:8080 から受け取らせる。入っている Asteria・設定・
知らせるパネルは、一時フォルダーの中の偽物。この Mac の Asteria には触らない。

  python3.12 mozc/tools/mac/test_update_notice.py
"""
import functools
import http.server
import os
import pathlib
import plistlib
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))
import sign_notice  # noqa: E402
import sign_update  # noqa: E402

NOTHING, FAILED, FOUND, OFF = 0, 1, 10, 12
OLD, NEW = "5.22.1.101", "5.23.1.101"
TAG = "mac-v5.23.0-beta.1"
requests: list[str] = []


class Handler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        requests.append(self.path)
        super().do_GET()


def new_key(path: pathlib.Path) -> pathlib.Path:
    subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", str(path)], check=True)
    return path


class Case:
    """1 つの場面。入っている版は OLD。"""

    def __init__(self, base: pathlib.Path, name: str, exe: pathlib.Path):
        self.home = base / name / "home"
        contents = base / name / "Asteria.app/Contents"
        self.profile = self.home / "Library/Application Support/Asteria"
        self.profile.mkdir(parents=True)
        dialog = contents / "Resources/ConfigDialog.app/Contents/MacOS/ConfigDialog"
        dialog.parent.mkdir(parents=True)
        self.shown = base / name / "shown"
        dialog.write_text(f'#!/bin/sh\necho "$@" >> "{self.shown}"\n/bin/cat >> "{self.shown}"\n')
        dialog.chmod(0o755)
        (contents / "Info.plist").write_bytes(plistlib.dumps({"CFBundleVersion": OLD}))
        self.exe = contents / "Resources/asteria_updater"
        shutil.copy2(exe, self.exe)

    def run(self, *args: str) -> tuple[int, str]:
        done = subprocess.run([str(self.exe), "--check", *args], env={"HOME": str(self.home)}, capture_output=True,
                              text=True, timeout=90)
        return done.returncode, done.stdout

    def panel(self) -> str:
        time.sleep(0.3)  # パネルは別のプロセスが書く。
        return self.shown.read_text() if self.shown.exists() else ""

    def forget_time(self) -> None:
        file = self.profile / "update-state.txt"
        file.write_text("".join(x for x in file.read_text().splitlines(True) if not x.startswith("last_check")))


def main() -> int:
    failed = 0

    def check(what: str, got, want) -> None:
        nonlocal failed
        ok = got == want
        failed += not ok
        print(f"{'ok  ' if ok else 'だめ'} {what}" + ("" if ok else f": {got!r}(ほしいのは {want!r})"))

    with tempfile.TemporaryDirectory() as d:
        base = pathlib.Path(d).resolve()
        site = base / "site"
        site.mkdir()
        notice = site / "mac-notice.txt"
        key, other = new_key(base / "key.pem"), new_key(base / "other.pem")
        target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target"))
        subprocess.run(["cargo", "build", "-q", "--locked", "-p", "asteria-updater", "--features", "test-source"], cwd=REPO,
                       env={**os.environ, "ASTERIA_UPDATE_TEST_KEY": sign_update.public_key(key)}, check=True)
        exe = target / "debug/asteria_updater"
        server = http.server.ThreadingHTTPServer(("localhost", 8080), functools.partial(Handler, directory=str(site)))
        threading.Thread(target=server.serve_forever, daemon=True).start()

        def put(build: str, percent: int = 100, signer: pathlib.Path = key, mac: bool = True, change: str = "速くなりました") -> None:
            data = (sign_notice.body(TAG, build, "ab" * 32, percent, [change]) if mac
                    else sign_update.body("5.23.0", build, percent, [change]))
            notice.write_bytes(sign_update.signed(data, signer))

        put(NEW)
        case = Case(base, "新しい版", exe)
        check("新しい版を見つける", case.run()[0], FOUND)
        check("パネルに、版と変更点を渡す", case.panel().splitlines()[0::1][:2] + case.panel().splitlines()[-1:],
              ["--mode=update_notice", "version 5.23.0-beta.1", "change 速くなりました"])
        count = len(requests)
        check("同じ日には、もう通信しない", (case.run()[0], len(requests)), (NOTHING, count))
        case.forget_time()
        check("同じ版では、パネルを 2 回出さない", (case.run()[0], case.panel().count("--mode")), (FOUND, 1))
        code, text = case.run("--settings")
        check("設定画面には、結果を返す", (code, "url https://github.com/aruiki/" in text and text.count("Asteria.pkg")), (FOUND, 1))
        check("設定画面からでは、パネルを出さない", case.panel().count("--mode"), 1)

        case = Case(base, "切ってある", exe)
        (case.profile / "update.ini").write_text("[General]\nenabled=false\n")
        count = len(requests)
        check("切ってあれば、通信もしない", (case.run()[0], case.run("--settings")[0], len(requests)), (OFF, OFF, count))
        check("自分で確かめれば、答える", case.run("--now")[0], FOUND)

        case = Case(base, "一部だけ", exe)
        (case.profile / "update-state.txt").write_text(f"lot={NEW} 50\n")
        put(NEW, percent=50)
        check("まだ番でなければ、知らせない", (case.run()[0], case.panel(), case.run("--settings")[0]), (FOUND, "", NOTHING))
        check("番でなくても、自分で確かめれば答える", case.run("--now")[0], FOUND)

        for what, build in (("同じ版", OLD), ("古い版", "5.21.9.101")):
            put(build)
            case = Case(base, what, exe)
            check(f"{what}なら、知らせない", (case.run()[0], case.run("--now")[0], case.panel()), (NOTHING, NOTHING, ""))

        def refused(what: str) -> None:
            case = Case(base, what, exe)
            check(f"{what}は、使わない", (case.run()[0], case.run("--now"), case.panel()), (FAILED, (FAILED, ""), ""))

        put(NEW, signer=other)
        refused("別の鍵の署名")
        put(NEW)
        notice.write_bytes(notice.read_bytes().replace(b"5.23.0", b"5.99.0"))
        refused("書き換えた情報")
        put(NEW, mac=False)
        refused("Windows の情報")
        notice.write_bytes(b"a" * 20000)
        refused("大きすぎるもの")
        notice.unlink()
        refused("ない情報")
        check("送ったのは、情報のファイルへの GET だけ", set(requests), {"/mac-notice.txt"})
    print("だめだったもの:", failed)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
