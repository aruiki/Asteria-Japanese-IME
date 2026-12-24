#!/usr/bin/env python3
"""Bazel の保存(--disk_cache のフォルダー)から、今回の実行で使わなかった結果を消す。

CI は前の回の保存を戻し、今回の結果を足して保存し直す。消さないと、もう使わない結果が 1 回に 0.35〜1.8 GB ずつたまる。
2026-12-24 には 8.7 GB になり、GitHub の上限(リポジトリ全体で 10 GB)を超えて、Qt と AI のモデルの保存が消えていた。

Bazel は結果を使うと、その結果が指すファイルも含めて更新時刻を新しくする(9.0.2 の DiskCacheClient.java)。保存から戻した
ファイルは前の回の時刻のままなので、ビルドを始めた時刻より古いものが、今回使わなかったもの。
Bazel にも大きさの上限(--experimental_disk_cache_gc_max_size)があるが、ビルドの後で手が空いたときに裏で動き、終わるのを
待つ方法がないので、保存する前の掃除には使えない。

  python mozc/tools/prune_disk_cache.py D:/bazel-disk-cache --since <ビルドを始めた時刻(UNIX 秒)>
"""
import argparse
import os
import pathlib


def prune(root: pathlib.Path, since: float) -> dict:
    """更新時刻が since より古いファイルを消し、残した分と消した分の数と大きさを返す。"""
    kept, unused = [], []
    for folder, _, names in os.walk(root):
        for name in names:
            path = os.path.join(folder, name)
            info = os.stat(path)
            (unused if info.st_mtime < since else kept).append((path, info.st_size))
    # 今回の結果が 1 つもないなら、時刻か場所の渡し間違い。空の保存を作ると、次の回が一から(1 時間以上)作り直しになる。
    if not kept:
        raise SystemExit(f"{root}: 今回使った結果が 1 つもないので、何も消さない")
    for path, _ in unused:
        os.remove(path)
    return {"kept": len(kept), "kept_bytes": sum(size for _, size in kept),
            "removed": len(unused), "removed_bytes": sum(size for _, size in unused)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("root", type=pathlib.Path)
    parser.add_argument("--since", type=float, required=True, help="ビルドを始めた時刻(UNIX 秒)")
    args = parser.parse_args()
    r = prune(args.root, args.since)
    print(f"使わなかった {r['removed']} 個({r['removed_bytes'] / 1e6:,.0f} MB)を消し、"
          f"今回使った {r['kept']} 個({r['kept_bytes'] / 1e6:,.0f} MB)を残した(どちらも圧縮する前の大きさ)")


if __name__ == "__main__":
    main()
