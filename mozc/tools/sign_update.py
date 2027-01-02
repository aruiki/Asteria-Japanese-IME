#!/usr/bin/env python3
"""新しい版を知らせるための情報(notice.txt)を作り、署名し、知らせ始める(docs/adr/0105)。

公開(GitHub Releases)を check_release.py で確かめた後、手元で動かす。秘密鍵は GitHub に置かない。

前の形の update.txt は置かない。v5.13.0〜v5.15.0 の更新役がそれを読み、SYSTEM の権限で画面なしに入れてしまう
(カスペルスキーが「トロイの木馬」とした動き。425 番)。

ふだんの鍵(既定の --key pc)は、公開に使う PC の TPM の中にだけある。取り出せないので、写しも盗み出しもできず、署名できるのは
その PC のその利用者だけ。PC が壊れたときのために、合い言葉を付けた予備の鍵(PEM)を別の場所に置く。

  python mozc/tools/sign_update.py make v5.24.0 --percent 10 --msi <確かめた Asteria64.msi> --change "変更点" --change "変更点" --out notice.txt
  python mozc/tools/sign_update.py publish notice.txt    # ここで知らせ始める。1 日待って報告がなければ --percent 100 でもう一度
  python mozc/tools/sign_update.py stop                  # まだ知らせていない人へ知らせるのを止める

鍵を作るとき(初めの 1 回だけ):

  python mozc/tools/sign_update.py new-key               # PC の鍵を作り、公開鍵を出す
  openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -aes-256-cbc -out <別の場所>\\asteria-update-spare.pem
  python mozc/tools/sign_update.py public-key <別の場所>\\asteria-update-spare.pem
  2 つの公開鍵を crates/asteria-updater/src/win.rs の PUBLIC_KEYS に書く。

notice.txt の形は crates/asteria-updater/src/info.rs。
"""
import argparse
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import tempfile

import check_release

REPO = check_release.REPO
SETUP = check_release.SETUP_EXE
CHANNEL = "update"  # aruiki/asteria-downloads の、版によらないリリース
NOTICE = "notice.txt"
PC_KEY = "pc"  # --key にこれを渡すと、この PC の TPM の中の鍵を使う
PC_KEY_NAME = "Asteria update signing"
# 鍵の名前とファイルは環境変数で渡す(引用符の問題を避ける)。出すのは 16 進だけ。
PC_KEY_SCRIPT = """
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
trap { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }
$name = $env:ASTERIA_KEY_NAME
$tpm = New-Object Security.Cryptography.CngProvider 'Microsoft Platform Crypto Provider'
if ($env:ASTERIA_KEY_ACTION -eq 'new') {
  if ([Security.Cryptography.CngKey]::Exists($name, $tpm)) { throw 'the key already exists' }
  $p = New-Object Security.Cryptography.CngKeyCreationParameters
  $p.Provider = $tpm
  $p.ExportPolicy = [Security.Cryptography.CngExportPolicies]::None
  $key = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, $name, $p)
} else {
  $key = [Security.Cryptography.CngKey]::Open($name, $tpm)
}
if ($env:ASTERIA_KEY_ACTION -eq 'sign') {
  $data = [IO.File]::ReadAllBytes($env:ASTERIA_KEY_FILE)
  $ecdsa = New-Object Security.Cryptography.ECDsaCng $key
  $ecdsa.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
  $out = $ecdsa.SignData($data)
} else {
  $out = $key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
}
[BitConverter]::ToString($out).Replace('-', '')
"""


# 知らせる窓に出す変更点の数と長さの上限(crates/asteria-updater/src/info.rs と同じ)。
MAX_CHANGES = 3
MAX_CHANGE_CHARS = 40


def body(version: str, build: str, percent: int = 100, changes: list[str] | None = None) -> bytes:
    if not 1 <= percent <= 100:
        raise ValueError("割合は 1〜100")
    changes = changes or []
    if len(changes) > MAX_CHANGES:
        raise ValueError(f"変更点は {MAX_CHANGES} つまで")
    for change in changes:
        if change != change.strip() or not 1 <= len(change) <= MAX_CHANGE_CHARS or not change.isprintable():
            raise ValueError(f"変更点は 1 行 {MAX_CHANGE_CHARS} 文字まで: {change!r}")
    base = f"https://github.com/{REPO}/releases"
    lines = ["asteria-update 2", f"version {version}", f"build {build}", f"url {base}/download/v{version}/{SETUP}",
             f"notes {base}/tag/v{version}", f"percent {percent}", *(f"change {c}" for c in changes)]
    return ("\n".join(lines) + "\n").encode("utf-8")


def raw_signature(der: bytes) -> bytes:
    """openssl の出す DER の署名(SEQUENCE { INTEGER r, INTEGER s })を、32 バイトずつの r と s にする。"""
    if len(der) < 8 or der[0] != 0x30 or der[1] != len(der) - 2:
        raise ValueError("DER の署名ではない")
    out, at = b"", 2
    for _ in range(2):
        if der[at] != 0x02:
            raise ValueError("DER の署名ではない")
        n = der[at + 1]
        value = int.from_bytes(der[at + 2:at + 2 + n], "big")
        out += value.to_bytes(32, "big")
        at += 2 + n
    if at != len(der):
        raise ValueError("DER の署名ではない")
    return out


def pc_key(action: str, file: pathlib.Path | None = None) -> bytes:
    """この PC の TPM の中の鍵を使う。new = 作る、public = 公開鍵、sign = file に署名する(r と s の 64 バイト)。"""
    env = {**os.environ, "ASTERIA_KEY_ACTION": action, "ASTERIA_KEY_NAME": PC_KEY_NAME, "ASTERIA_KEY_FILE": str(file or "")}
    done = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", PC_KEY_SCRIPT], env=env,
                          capture_output=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        raise SystemExit(f"PC の鍵を使えない({action}): {done.stderr.strip()[:300]}")
    return bytes.fromhex(done.stdout.strip())


def public_blob(blob: bytes) -> str:
    """BCRYPT_ECCKEY_BLOB(種類 ECS1、座標 1 つの長さ 32、X、Y)から、X と Y の 16 進。"""
    if len(blob) != 72 or blob[:8] != b"ECS1\x20\x00\x00\x00":
        raise ValueError("P-256 の鍵ではない")
    return blob[8:].hex()


def public_pem(xy: str) -> bytes:
    """X と Y の 16 進から、openssl が読める公開鍵(DER)。"""
    return bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200" + "04" + xy)


def der_signature(raw: bytes) -> bytes:
    """r と s(32 バイトずつ)を、openssl が読む DER の署名にする。"""
    parts = b""
    for half in (raw[:32], raw[32:]):
        number = half.lstrip(b"\0") or b"\0"
        if number[0] & 0x80:
            number = b"\0" + number
        parts += b"\x02" + bytes([len(number)]) + number
    return b"\x30" + bytes([len(parts)]) + parts


def sign(data: bytes, key: pathlib.Path | str) -> bytes:
    with tempfile.TemporaryDirectory() as d:
        src, sig, pub = (pathlib.Path(d) / n for n in ("body", "sig", "pub.pem"))
        src.write_bytes(data)
        if key == PC_KEY:
            raw = pc_key("sign", src)
            # 作った署名を、別の実装(openssl)でも確かめる。
            sig.write_bytes(der_signature(raw))
            pub.write_bytes(public_pem(public_key(PC_KEY)))
            subprocess.run(["openssl", "dgst", "-sha256", "-keyform", "DER", "-verify", str(pub), "-signature", str(sig), str(src)],
                           check=True, stdout=subprocess.DEVNULL)
            return raw
        subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(key), "-out", str(sig), str(src)], check=True)
        subprocess.run(["openssl", "pkey", "-in", str(key), "-pubout", "-out", str(pub)], check=True)
        subprocess.run(["openssl", "dgst", "-sha256", "-verify", str(pub), "-signature", str(sig), str(src)],
                       check=True, stdout=subprocess.DEVNULL)
        return raw_signature(sig.read_bytes())


def signed(data: bytes, key: pathlib.Path | str) -> bytes:
    return data + f"signature {sign(data, key).hex()}\n".encode("ascii")


def public_key(key: pathlib.Path | str) -> str:
    """exe に書き込む公開鍵(X と Y の 16 進)。"""
    if key == PC_KEY:
        return public_blob(pc_key("public"))
    der = subprocess.run(["openssl", "pkey", "-in", str(key), "-pubout", "-outform", "DER"], check=True,
                         capture_output=True).stdout
    # SubjectPublicKeyInfo の最後は、圧縮しない点(04 X Y)。
    if len(der) != 91 or der[-65] != 4:
        raise ValueError("P-256 の鍵ではない")
    return der[-64:].hex()


def make(tag: str, msi: pathlib.Path, key: pathlib.Path | str, out: pathlib.Path, percent: int, changes: list[str]) -> None:
    release = json.loads(check_release.run(["gh", "api", f"repos/{REPO}/releases/tags/{tag}"]))
    if release["draft"] or release["prerelease"]:
        raise SystemExit(f"{tag} は正式版ではない")
    if SETUP not in [a["name"] for a in release["assets"]]:
        raise SystemExit(f"{tag} に {SETUP} がない")
    data = body(tag.removeprefix("v"), check_release.msi_version(msi), percent, changes)
    out.write_bytes(signed(data, key))
    print(out.read_text(encoding="utf-8"))


def publish(file: pathlib.Path) -> None:
    if file.name != NOTICE:
        raise SystemExit(f"ファイルの名前は {NOTICE} にする")
    downloads = check_release.DOWNLOADS_REPO
    if subprocess.run(["gh", "release", "view", CHANNEL, "--repo", downloads], capture_output=True).returncode != 0:
        check_release.run(["gh", "release", "create", CHANNEL, "--repo", downloads, "--latest=false", "--title", "Update information",
                           "--notes", f"Signed information about the newest Asteria. Installed copies read {NOTICE} once a day."])
    check_release.run(["gh", "release", "upload", CHANNEL, str(file), "--repo", downloads, "--clobber"])
    assets = json.loads(check_release.run(["gh", "api", f"repos/{downloads}/releases/tags/{CHANNEL}"]))["assets"]
    want = "sha256:" + hashlib.sha256(file.read_bytes()).hexdigest()
    if [a.get("digest") for a in assets if a["name"] == file.name] != [want]:
        raise SystemExit(f"置いたものが手元の {NOTICE} と違う。sign_update.py stop で止めて調べる")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    m = sub.add_parser("make")
    m.add_argument("tag")
    m.add_argument("--percent", type=int, required=True, help="知らせる PC の割合。はじめは 10、報告がなければ 100")
    m.add_argument("--msi", type=pathlib.Path, required=True)
    m.add_argument("--change", action="append", default=[], help=f"知らせる窓に出す変更点(1 つ {MAX_CHANGE_CHARS} 文字まで、{MAX_CHANGES} つまで)")
    m.add_argument("--key", default=PC_KEY, help="秘密鍵の PEM。既定の pc は、この PC の TPM の中の鍵")
    m.add_argument("--out", type=pathlib.Path, default=pathlib.Path(NOTICE))
    p = sub.add_parser("publish")
    p.add_argument("file", type=pathlib.Path)
    sub.add_parser("stop")
    sub.add_parser("new-key")
    k = sub.add_parser("public-key")
    k.add_argument("key", nargs="?", default=PC_KEY)
    args = ap.parse_args()
    downloads = check_release.DOWNLOADS_REPO
    if args.command == "make":
        make(args.tag, args.msi, args.key, args.out, args.percent, args.change)
    elif args.command == "publish":
        publish(args.file)
        print("知らせ始めた")
    elif args.command == "stop":
        check_release.run(["gh", "release", "delete-asset", CHANNEL, NOTICE, "--repo", downloads, "--yes"])
        print("知らせるのを止めた")
    elif args.command == "new-key":
        print(public_blob(pc_key("new")))
    else:
        print(public_key(args.key))
    return 0


if __name__ == "__main__":
    sys.exit(main())
