#!/usr/bin/env python3
"""インストーラーの追加部品(高速化・mitsume・AI のモデルの MSI)を、中身が変わらない限り作り直さない(docs/adr/0092)。

MSI は同じ材料から作っても毎回別の製品コードになり、Setup は「違う部品」とみなして受け取り直す。v5.12.6 までは、
更新のたびに中身の同じ 2 つの MSI(約 940 MB)を受け取り直していた。前に公開した MSI をそのまま使えば、入っている PC では
受け取りも入れ直しもしない。

`mozc/bundle/parts.json` に、使う MSI(公開した版・大きさ・SHA-256)と、作ったときの材料のハッシュを書く。
材料(MSI の定義・作り方・モデルや DLL の版)を変えると、ハッシュが合わなくなり、CI は今までどおり作る。

  python mozc/tools/parts.py fetch AsteriaCuda64.msi        # 使えるなら受け取る。作り直しが要るなら終了コード 3
  python mozc/tools/parts.py pin AsteriaCuda64.msi v5.13.0  # 作り直した版を公開した後、次からそれを使うように書く
"""
import argparse
import hashlib
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
TABLE = ROOT / "mozc" / "bundle" / "parts.json"
REPO = "aruiki/asteria-downloads"
REBUILD = 3

# 部品ごとの材料。ここにあるファイルのどれかが変わったら作り直す。
INPUTS = {
    "AsteriaCuda64.msi": ["mozc/cuda-addon"],
    "AsteriaMitsume64.msi": ["mozc/mitsume-addon", "training/mitsume"],
    "AsteriaModels64.msi": ["mozc/models-addon", "training/zenz", "training/genmai", "training/llm"],
}


def inputs_hash(name: str, root: pathlib.Path = ROOT) -> str:
    """材料のファイルの名前と中身のハッシュ。改行の違い(Windows の checkout)は数えない。

    数えるのは git が管理しているファイルだけ。ビルドの途中で training/zenz/models/ などに受け取ったモデルまで数えると、
    「材料が変わった」とみなして作り直してしまう(v5.14.0 の公開で起き、更新する人が 1.5 GB を受け取り直した)。
    """
    out = hashlib.sha256()
    for folder in INPUTS[name]:
        tracked = subprocess.run(["git", "-C", str(root), "ls-files", "-z", "--", folder],
                                 check=True, capture_output=True, encoding="utf-8").stdout
        files = [root / p for p in sorted(tracked.split("\0")) if p]
        if not files:
            raise FileNotFoundError(root / folder)
        for p in files:
            data = p.read_bytes().replace(b"\r\n", b"\n")
            out.update(f"{p.relative_to(root).as_posix()}\0{len(data)}\0".encode())
            out.update(data)
    return out.hexdigest()


def reusable(name: str, table: dict, root: pathlib.Path = ROOT):
    """そのまま使える MSI の情報。材料が変わっていれば None。"""
    part = table.get(name)
    return part if part and part["inputs"] == inputs_hash(name, root) else None


def file_sha256(path: pathlib.Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def matches(path: pathlib.Path, part: dict) -> bool:
    return path.stat().st_size == part["size"] and file_sha256(path) == part["sha256"]


def fetch(name: str, out: pathlib.Path) -> int:
    part = reusable(name, json.loads(TABLE.read_text(encoding="utf-8")))
    if part is None:
        print(f"{name}: 材料が parts.json のときと違うので、作り直す")
        return REBUILD
    subprocess.run(["gh", "release", "download", part["tag"], "--repo", REPO, "--pattern", name,
                    "--output", str(out), "--clobber"], check=True)
    if not matches(out, part):
        out.unlink()
        raise SystemExit(f"{name}: 受け取ったものが parts.json と違う")
    print(f"{name}: {part['tag']} で公開したものをそのまま使う")
    return 0


def pin(name: str, tag: str) -> int:
    release = json.loads(subprocess.run(["gh", "api", f"repos/{REPO}/releases/tags/{tag}"],
                                        check=True, capture_output=True, encoding="utf-8").stdout)
    asset = next((a for a in release["assets"] if a["name"] == name), None)
    if asset is None or not str(asset.get("digest", "")).startswith("sha256:"):
        raise SystemExit(f"{REPO} の {tag} に {name}(と SHA-256)がない")
    table = json.loads(TABLE.read_text(encoding="utf-8")) if TABLE.exists() else {}
    table[name] = {"tag": tag, "size": asset["size"], "sha256": asset["digest"].removeprefix("sha256:"),
                   "inputs": inputs_hash(name)}
    TABLE.write_text(json.dumps(table, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8",
                     newline="\n")
    print(f"{name}: 次から {tag} のものを使う")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    f = sub.add_parser("fetch")
    f.add_argument("name", choices=INPUTS)
    f.add_argument("--out", type=pathlib.Path)
    p = sub.add_parser("pin")
    p.add_argument("name", choices=INPUTS)
    p.add_argument("tag")
    args = parser.parse_args()
    if args.command == "fetch":
        return fetch(args.name, args.out or pathlib.Path(args.name))
    return pin(args.name, args.tag)


if __name__ == "__main__":
    sys.exit(main())
