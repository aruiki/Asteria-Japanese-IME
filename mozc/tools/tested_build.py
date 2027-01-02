"""試験に使った組み立てを、そのまま公開してよいか確かめる(docs/adr/0130)。

「Mozc (Windows)」を from_run(実行の番号)を付けて動かすと、新しく組み立てずに、その実行が作った MSI を公開する。
その前に次のことを見て、1 つでも外れたら終了コード 1 で終わる。

- このリポジトリの main を組み立てた「Mozc (Windows)」の実行で、成功で終わっている(単体テストと、導入した MSI の実入力の検査を含む)。
- 4 つの MSI が残っている(GitHub が残すのは 90 日)。
- 組み立てた後の main に、MSI の中身に関係する変更がない。関係するファイルは、main に入ると組み立てが動くファイルと同じ
  (.github/workflows/mozc-windows.yml の on.push.paths)。説明文や道具だけの変更は、あってもよい。

--mac を付けると、「Mozc (macOS)」が作った Asteria.pkg を見る(docs/adr/0144)。後の main の変更は見ない。Mac 版は、公開すると決めたコミットから手で
組み立てるもので、main に何かが入るたびには作らないため。

使い方(ワークフローから。履歴を全部取得しておく): python -X utf8 mozc/tools/tested_build.py <実行の番号> [--mac] [--repo owner/name]
  標準出力に SHA=(組み立てたコミット)を書く。リリースのタグは、このコミットに付ける。
"""
import argparse
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
REPO = "aruiki/Asteria-Japanese-IME"
WORKFLOW = ".github/workflows/mozc-windows.yml"
MSIS = ("Asteria64.msi", "AsteriaModels64.msi", "AsteriaCuda64.msi", "AsteriaMitsume64.msi")
MAC_WORKFLOW = ".github/workflows/mozc-macos.yml"
MAC_FILES = ("Asteria.pkg",)


def build_paths(workflow: str) -> list[str]:
    """main に入ると組み立てが動くファイル(on.push.paths)を、git の指定の形にして返す。"""
    found = re.search(r"(?m)^  push:\n(?:    .*\n)*?    paths:\n((?:      .*\n)+)", workflow)
    lines = found.group(1).splitlines() if found else []
    paths = [line.strip()[2:].strip().strip("'\"") for line in lines if line.strip().startswith("- ")]
    if not any(not p.startswith("!") for p in paths):
        raise ValueError(f"{WORKFLOW} の on.push.paths を読めない")
    return [f":(top,glob,exclude){p[1:]}" if p.startswith("!") else f":(top,glob){p}" for p in paths]


def check_run(run: dict, artifacts: list[dict], repo: str, workflow: str = WORKFLOW, files: tuple[str, ...] = MSIS) -> list[str]:
    """公開に使えない理由。空なら使える。"""
    bad = []
    if run["path"].split("@")[0] != workflow:
        bad.append(f"{workflow} の実行ではない: {run['path']}")
    if (run["head_repository"] or {}).get("full_name") != repo or run["head_branch"] != "main" \
            or run["event"] not in ("push", "workflow_dispatch"):
        bad.append(f"main の組み立てではない: {run['head_branch']}({run['event']})")
    if run["conclusion"] != "success":
        bad.append(f"成功で終わっていない: {run['status']} {run['conclusion'] or ''}".rstrip())
    left = {a["name"] for a in artifacts if not a["expired"]}
    bad += [f"{name} が残っていない" for name in files if name not in left]
    return bad


def git(*args: str, root: pathlib.Path = ROOT) -> subprocess.CompletedProcess:
    return subprocess.run(["git", "-C", str(root), *args], capture_output=True, encoding="utf-8")


def check_source(sha: str, root: pathlib.Path = ROOT) -> list[str]:
    """組み立てたコミットから今のコミットまでに、MSI の中身に関係する変更がないか。"""
    if git("merge-base", "--is-ancestor", sha, "HEAD", root=root).returncode != 0:
        return [f"組み立てたコミット {sha} が、今のコミットの履歴にない"]
    paths = build_paths((root / WORKFLOW).read_text(encoding="utf-8"))
    diff = git("diff", "--name-only", "--no-renames", sha, "HEAD", "--", *paths, root=root)
    if diff.returncode != 0:
        return [f"変更を比べられない: {diff.stderr.strip()}"]
    return [f"組み立てた後に変わっている: {name}" for name in diff.stdout.splitlines()]


def api(path: str) -> dict:
    return json.loads(subprocess.run(["gh", "api", path], check=True, capture_output=True, encoding="utf-8").stdout)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("run_id", type=int)
    ap.add_argument("--repo", default=REPO)
    ap.add_argument("--mac", action="store_true", help="Mac 版の組み立てを見る")
    args = ap.parse_args()
    run = api(f"repos/{args.repo}/actions/runs/{args.run_id}")
    artifacts = api(f"repos/{args.repo}/actions/runs/{args.run_id}/artifacts?per_page=100")["artifacts"]
    if args.mac:
        bad = check_run(run, artifacts, args.repo, MAC_WORKFLOW, MAC_FILES)
    else:
        bad = check_run(run, artifacts, args.repo) or check_source(run["head_sha"])
    for line in bad:
        print(line, file=sys.stderr)
    if bad:
        print("この組み立ては公開に使えない。main の新しい組み立てを待って、試験をしてから公開する。", file=sys.stderr)
        return 1
    print(f"実行 {args.run_id}({run['created_at']})の {'pkg' if args.mac else 'MSI'} をそのまま公開する: コミット {run['head_sha']}", file=sys.stderr)
    print(f"SHA={run['head_sha']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
