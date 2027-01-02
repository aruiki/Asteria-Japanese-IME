#!/usr/bin/env python3
"""Mac 版の新しい版を知らせる情報(mac-notice.txt)を作り、署名する(docs/adr/0145)。

公開の後に、署名する人の Mac で:

  python3.12 mozc/tools/mac/sign_notice.py make mac-v5.23.0-beta.1 --pkg <試した Asteria.pkg> --key <鍵のファイル> --percent 100 --change "変更点"

  試した pkg と、公開されている pkg の SHA-256 が同じときだけ署名する。合い言葉を聞かれる。できた mac-notice.txt をメンテナに渡す。

置くときと止めるとき(asteria-downloads に書き込める人。どの OS でもよい):

  python mozc/tools/mac/sign_notice.py publish mac-notice.txt    # 署名を確かめてから置く。ここで知らせ始める
  python mozc/tools/mac/sign_notice.py stop

鍵を作るとき(初めの 1 回だけ):

  python3.12 mozc/tools/mac/sign_notice.py new-key <鍵のファイル>  # 合い言葉を 2 回聞かれる。公開鍵が出る
  公開鍵を crates/asteria-updater/src/info.rs の MAC_PUBLIC_KEYS に書く。
"""
import argparse
import getpass
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import check_release  # noqa: E402
import sign_update  # noqa: E402

NOTICE = "mac-notice.txt"
PKG = "Asteria.pkg"
HEADER = "asteria-mac-update 2"
MIN_PASSPHRASE = 16
INFO_RS = HERE.parents[2] / "crates/asteria-updater/src/info.rs"
TAG = re.compile(r"mac-v(\d+\.\d+\.\d+(?:-beta\.\d+)?)")


def sha256(path: pathlib.Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def body(tag: str, build: str, pkg_sha256: str, percent: int, changes: list[str]) -> bytes:
    found = TAG.fullmatch(tag)
    if not found:
        raise ValueError(f"タグは mac-vX.Y.Z か mac-vX.Y.Z-beta.N: {tag}")
    if not re.fullmatch(r"\d+(\.\d+){3}", build) or not re.fullmatch(r"[0-9a-f]{64}", pkg_sha256):
        raise ValueError("pkg の版か SHA-256 の形が違う")
    # 割合と変更点の決まりは、Windows 版と同じ。
    shared = sign_update.body("0", build, percent, changes).decode("utf-8").splitlines()
    rest = [line for line in shared if line.startswith(("percent ", "change "))]
    base = f"https://github.com/{check_release.REPO}/releases"
    lines = [HEADER, f"version {found[1]}", f"build {build}", f"url {base}/download/{tag}/{PKG}", f"notes {base}/tag/{tag}",
             f"sha256 {pkg_sha256}", *rest]
    return ("\n".join(lines) + "\n").encode("utf-8")


def pkg_build(pkg: pathlib.Path) -> str:
    """pkg の中の、アプリの部品の版。"""
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["/usr/bin/xar", "-xf", str(pkg.resolve()), f"{PKG}/PackageInfo"], cwd=tmp, check=True)
        text = (pathlib.Path(tmp) / PKG / "PackageInfo").read_text(encoding="utf-8")
    found = re.search(r'<pkg-info[^>]* identifier="dev\.stemstudio\.pkg\.Asteria"[^>]* version="([\d.]+)"', text)
    if not found:
        raise SystemExit(f"{pkg} は Asteria の pkg ではない")
    return found[1]


def check_published(release: dict, pkg_sha256: str) -> None:
    """公開されている pkg が、手元で試したものと同じか。"""
    if release["draft"]:
        raise SystemExit("まだ公開されていない")
    digests = [a.get("digest") for a in release["assets"] if a["name"] == PKG]
    if digests != [f"sha256:{pkg_sha256}"]:
        raise SystemExit(f"公開されている {PKG} が、試したものと違う。署名しない: {digests}")


def openssl(args: list[str], passphrase: str, data: bytes | None = None) -> bytes:
    """合い言葉は、ほかのプログラムから見える引数や環境変数ではなく、パイプで渡す。"""
    read, write = os.pipe()
    try:
        os.write(write, passphrase.encode("utf-8") + b"\n")
        os.close(write)
        command = ["openssl", *(a.replace("@PASS@", f"fd:{read}") for a in args)]
        done = subprocess.run(command, input=data, pass_fds=(read,), capture_output=True)
    finally:
        os.close(read)
    if done.returncode != 0:
        raise SystemExit("鍵を使えない。合い言葉が違うかもしれない")
    return done.stdout


def new_key(path: pathlib.Path, passphrase: str) -> None:
    """鍵を作る。合い言葉を付けた形でしか、ファイルに書かない。"""
    if len(passphrase) < MIN_PASSPHRASE:
        raise SystemExit(f"合い言葉は {MIN_PASSPHRASE} 文字以上にする")
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    plain = subprocess.run(["openssl", "genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256",
                            "-pkeyopt", "ec_param_enc:named_curve"], check=True, capture_output=True).stdout
    locked = openssl(["pkcs8", "-topk8", "-v2", "aes-256-cbc", "-passout", "@PASS@"], passphrase, plain)
    if b"BEGIN ENCRYPTED PRIVATE KEY" not in locked:
        raise SystemExit("鍵に合い言葉が付いていない")
    with open(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as f:
        f.write(locked)


def public_key(key: pathlib.Path, passphrase: str) -> str:
    """アプリに書き込む公開鍵(X と Y の 16 進)。"""
    der = openssl(["pkey", "-in", str(key), "-passin", "@PASS@", "-pubout", "-outform", "DER"], passphrase)
    if len(der) != 91 or der[-65] != 4:
        raise SystemExit("P-256 の鍵ではない")
    return der[-64:].hex()


def is_valid(data: bytes, signature: bytes, xy: str) -> bool:
    with tempfile.TemporaryDirectory() as tmp:
        src, sig, pub = (pathlib.Path(tmp) / n for n in ("body", "sig", "pub.der"))
        src.write_bytes(data)
        sig.write_bytes(sign_update.der_signature(signature))
        pub.write_bytes(sign_update.public_pem(xy))
        return subprocess.run(["openssl", "dgst", "-sha256", "-keyform", "DER", "-verify", str(pub), "-signature", str(sig), str(src)],
                              capture_output=True).returncode == 0


def signed(data: bytes, key: pathlib.Path, passphrase: str) -> bytes:
    signature = sign_update.raw_signature(openssl(["dgst", "-sha256", "-sign", str(key), "-passin", "@PASS@"], passphrase, data))
    if not is_valid(data, signature, public_key(key, passphrase)):
        raise SystemExit("作った署名を確かめられない")
    return data + f"signature {signature.hex()}\n".encode("ascii")


def app_keys(source: str) -> list[str]:
    """アプリに入っている公開鍵(info.rs の MAC_PUBLIC_KEYS)。"""
    found = re.search(r"MAC_PUBLIC_KEYS: &\[\[u8; 64\]\] = &\[(.*?)\];", source, re.S)
    digits = "".join(re.findall(r"0x([0-9a-f]{2})", found[1])) if found else ""
    return [digits[i:i + 128] for i in range(0, len(digits), 128)]


def check_notice(data: bytes, keys: list[str]) -> None:
    """置いてよいお知らせか。アプリが読めないものや、知らない鍵のものは置かない。"""
    text, found, signature = data.rpartition(b"\nsignature ")
    if not found or not data.startswith(f"{HEADER}\n".encode()):
        raise SystemExit("Mac 版のお知らせではない")
    if not re.fullmatch(rb"[0-9a-f]{128}\n", signature):
        raise SystemExit("署名の形が違う")
    if not any(is_valid(text + b"\n", bytes.fromhex(signature.decode()), key) for key in keys):
        raise SystemExit("アプリに入っている鍵の署名ではない。置かない")


def make(tag: str, pkg: pathlib.Path, key: pathlib.Path, out: pathlib.Path, percent: int, changes: list[str]) -> None:
    digest = sha256(pkg)
    data = body(tag, pkg_build(pkg), digest, percent, changes)
    check_published(json.loads(check_release.run(["gh", "api", f"repos/{check_release.REPO}/releases/tags/{tag}"])), digest)
    print(data.decode("utf-8"))
    passphrase = getpass.getpass("鍵の合い言葉: ")
    if public_key(key, passphrase) not in app_keys(INFO_RS.read_text(encoding="utf-8")):
        raise SystemExit("この鍵は、アプリに入っていない")
    out.write_bytes(signed(data, key, passphrase))
    print(f"署名した: {out}")


def publish(file: pathlib.Path) -> None:
    if file.name != NOTICE:
        raise SystemExit(f"ファイルの名前は {NOTICE} にする")
    check_notice(file.read_bytes(), app_keys(INFO_RS.read_text(encoding="utf-8")))
    downloads = check_release.DOWNLOADS_REPO
    check_release.run(["gh", "release", "upload", sign_update.CHANNEL, str(file), "--repo", downloads, "--clobber"])
    assets = json.loads(check_release.run(["gh", "api", f"repos/{downloads}/releases/tags/{sign_update.CHANNEL}"]))["assets"]
    if [a.get("digest") for a in assets if a["name"] == NOTICE] != [f"sha256:{sha256(file)}"]:
        raise SystemExit(f"置いたものが手元の {NOTICE} と違う。stop で止めて調べる")
    print("知らせ始めた")


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    m = sub.add_parser("make")
    m.add_argument("tag")
    m.add_argument("--pkg", type=pathlib.Path, required=True, help="手元で試した Asteria.pkg")
    m.add_argument("--percent", type=int, required=True, help="知らせる Mac の割合(1〜100)")
    m.add_argument("--change", action="append", default=[], help=f"変更点(1 つ {sign_update.MAX_CHANGE_CHARS} 文字、{sign_update.MAX_CHANGES} つまで)")
    m.add_argument("--key", type=pathlib.Path, required=True, help="鍵のファイル")
    m.add_argument("--out", type=pathlib.Path, default=pathlib.Path(NOTICE))
    sub.add_parser("publish").add_argument("file", type=pathlib.Path)
    sub.add_parser("stop")
    sub.add_parser("new-key").add_argument("key", type=pathlib.Path)
    args = ap.parse_args()
    if args.command == "make":
        make(args.tag, args.pkg, args.key, args.out, args.percent, args.change)
    elif args.command == "publish":
        publish(args.file)
    elif args.command == "stop":
        check_release.run(["gh", "release", "delete-asset", sign_update.CHANNEL, NOTICE, "--repo", check_release.DOWNLOADS_REPO, "--yes"])
        print("知らせるのを止めた")
    else:
        if args.key.exists():
            raise SystemExit(f"鍵はもうある: {args.key}")
        passphrase = getpass.getpass("新しい鍵の合い言葉(画面には出ない): ")
        if getpass.getpass("もう一度: ") != passphrase:
            raise SystemExit("2 回の合い言葉が違う。もう一度動かす")
        new_key(args.key, passphrase)
        print(f"できた: {args.key}\n公開鍵: {public_key(args.key, passphrase)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
