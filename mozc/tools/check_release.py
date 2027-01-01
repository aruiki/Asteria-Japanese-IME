"""公開した MSI を確かめる(作業カード 35)。リリースの後に必ず回す。

GitHub Releases から `Asteria64.msi`（旧版は `Kotori64.msi`） と `.sha256` を取り、次を確かめる(5.1.0 からは版つきの
`Asteria-<版>-x64.msi` が同じ中身かも見る)。1 つでも外れたら終了コード 1。
5.6.0 からの本体のリリースは `Asteria-Setup.exe` と `checksums.txt` だけを持つ(docs/adr/0091)。そのときは
`checksums.txt` が Setup.exe と合うかを見て、MSI は配布用のリポジトリ(aruiki/asteria-downloads の同じタグ)から取り、
GitHub の出す SHA-256 と比べる。
- SHA-256 が `.sha256` と一致する
- MSI の大きさが 1.8 GiB 以下(GitHub Releases の 1 ファイルの上限 2 GiB の手前で気づく。カード 40)
- MSI の ProductVersion が、比べる版(既定は 1 つ前のリリース)より大きい(上書きで入れ替わるための条件)
- 展開した中身に、同梱するモデルと実行ファイルと第三者の表示がそろっていて、入れない物(通信の部品)がない
- `mozc_server.exe` のファイルの版が ProductVersion と一致する
前の版と違う部品(AI のモデル・高速化・mitsume の MSI)があれば「注意」と出す。材料を変えたときのほかは、出ないのが正しい。

使い方: python mozc/tools/check_release.py [タグ(既定は Latest)] [--work フォルダ]
       python mozc/tools/check_release.py --local <MSI>(手元でビルドした MSI の中身だけを確かめる)
  公開済みMSIからの更新も確認: --local <候補MSI> --previous-local <公開済みMSI>
  gh(GitHub CLI)と Windows の msiexec を使う。
"""
import argparse
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys

REPO = "aruiki/Asteria-Japanese-IME"
DOWNLOADS_REPO = "aruiki/asteria-downloads"
SETUP_EXE = "Asteria-Setup.exe"
MODELS_MSI = "AsteriaModels64.msi"
# AI のモデル。v5.12.6 までは本体の MSI、その後は MODELS_MSI に入っている(docs/adr/0098)。
MODELS = ["zenz-v2.5-small-q8_0.gguf", "genmai-310M-q8_0.gguf", "tinyswallow-1.5b-q5_k_m.gguf"]
BUNDLED = ["mozc_server.exe", "mozc_tool.exe", "mozc_renderer.exe", "mozc_tip64.dll", "llama.dll",
           # AI で文を選び直すエンジンと辞書(docs/adr/0093)
           "asteria_engine.dll", "asteria_system.dict", "asteria_updater.exe",
           "NOTICE-zenz.txt", "NOTICE-tinyswallow.txt",
           "KotoriEnglish.tsv", "KotoriEnglish-source.json", "NOTICE-katakana-english.txt",
           # 第三者の表示(作業カード 41、REQ-16-1)
           "NOTICE-third-party.txt", "LICENSE-llama.cpp.txt", "LICENSE-llvm-openmp.txt", "LICENSE-GPL-3.0.txt",
           "documents/credits_en.html"]
# 入れない物。ggml-rpc.dll は別の PC に計算を任せる通信の部品(REQ-15-1、作業カード 41)。
# ggml-cpu-sapphirerapids.dll は、AMX のある CPU で、モデルを片付けるたびに変換サーバーを落とす(b11259 の誤り)。
ABSENT = ["ggml-rpc.dll", "ggml-cpu-sapphirerapids.dll"]
MAX_MSI_BYTES = int(1.8 * 2**30)
RELEASE_LIST_LIMIT = 100


def run(cmd, **kw):
    # gh の出力は UTF-8。日本語の Windows の既定(cp932)で読むと、リリースノートの文字で落ちる。
    return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace",
                          check=True, **kw).stdout.strip()


def ps(script: str) -> str:
    return run(["powershell", "-NoProfile", "-Command", script])


def msi_version(msi: pathlib.Path) -> str:
    return ps(
        "$wi = New-Object -ComObject WindowsInstaller.Installer;"
        f"$db = $wi.GetType().InvokeMember('OpenDatabase','InvokeMethod',$null,$wi,@('{msi}',0));"
        "$v = $db.GetType().InvokeMember('OpenView','InvokeMethod',$null,$db,"
        "@(\"SELECT Value FROM Property WHERE Property='ProductVersion'\"));"
        "$v.GetType().InvokeMember('Execute','InvokeMethod',$null,$v,$null);"
        "$r = $v.GetType().InvokeMember('Fetch','InvokeMethod',$null,$v,$null);"
        "$r.GetType().InvokeMember('StringData','GetProperty',$null,$r,1)")


def versioned_asset_name(tag):
    """5.1.0 からの版つきの配布名(Asteria-5.1.0-x64.msi)。中身は Asteria64.msi と同じ。"""
    return "Asteria-" + tag.lstrip("v") + "-x64.msi"


def check_versioned_asset(assets, tag, sha256, check):
    """版つきの添付があれば、GitHub が出す SHA-256 が Asteria64.msi と同じで、.sha256 も添付されているかを見る。"""
    name = versioned_asset_name(tag)
    by_name = {asset["name"]: asset for asset in assets}
    if name not in by_name:
        print(f"--  版つきの配布名 {name} はない(5.1.0 より前の版か、Setup.exe だけのリリース)")
        return
    digest = (by_name[name].get("digest") or "").removeprefix("sha256:")
    check(digest == sha256, f"版つきの配布名 {name} の中身が Asteria64.msi と同じ")
    check(name + ".sha256" in by_name, f"版つきの配布名 {name}.sha256 の添付")


def choose_asset_name(names):
    """新しい配布名を優先し、旧版の添付名をそのまま確認する。"""
    for name in ("Asteria64.msi", "Kotori64.msi"):
        if name in names and name + ".sha256" in names:
            return name
    raise ValueError("MSIと対応するsha256の添付がない")


def download_from_setup_release(tag: str, dest: pathlib.Path, check=None) -> pathlib.Path:
    """Setup.exe だけのリリース(0091)。checksums.txt を確かめ、MSI は配布用のリポジトリから取る。

    MSI の `.sha256` は配布用のリポジトリにないので、GitHub の出す SHA-256 を書いて、呼び出し元の比べ方に合わせる。
    """
    if check is not None:
        run(["gh", "release", "download", tag, "--repo", REPO, "--pattern", SETUP_EXE,
             "--pattern", "checksums.txt", "--dir", str(dest), "--clobber"])
        sums = dict(reversed(line.split(None, 1)) for line in
                    (dest / "checksums.txt").read_text(encoding="utf-8").splitlines() if line.strip())
        want = sums.get("*" + SETUP_EXE, sums.get(SETUP_EXE, ""))
        got = hashlib.sha256((dest / SETUP_EXE).read_bytes()).hexdigest()
        check(got == want, f"checksums.txt の {SETUP_EXE} の SHA-256 {got[:16]}…")
    assets = json.loads(run(["gh", "api", f"repos/{DOWNLOADS_REPO}/releases/tags/{tag}"]))["assets"]
    digests = {a["name"]: a.get("digest") or "" for a in assets}
    digest = digests.get("Asteria64.msi", "")
    if not digest.startswith("sha256:"):
        raise ValueError(f"{DOWNLOADS_REPO} の {tag} に Asteria64.msi がない")
    run(["gh", "release", "download", tag, "--repo", DOWNLOADS_REPO, "--pattern", "Asteria64.msi",
         "--dir", str(dest), "--clobber"])
    msi = dest / "Asteria64.msi"
    msi.with_name(msi.name + ".sha256").write_text(digest.removeprefix("sha256:") + "  Asteria64.msi\n")
    if MODELS_MSI in digests:
        run(["gh", "release", "download", tag, "--repo", DOWNLOADS_REPO, "--pattern", MODELS_MSI,
             "--dir", str(dest), "--clobber"])
        if check is not None:
            with (dest / MODELS_MSI).open("rb") as f:
                got = hashlib.file_digest(f, "sha256").hexdigest()
            check("sha256:" + got == digests[MODELS_MSI], f"{MODELS_MSI} の SHA-256 {got[:16]}…")
    print(f"--  {tag} の MSI は {DOWNLOADS_REPO} から取った")
    return msi


def download(tag: str, dest: pathlib.Path, check=None) -> pathlib.Path:
    dest.mkdir(parents=True, exist_ok=True)
    release = json.loads(run(["gh", "release", "view", tag, "--repo", REPO,
                              "--json", "assets"]))
    names = [asset["name"] for asset in release["assets"]]
    if SETUP_EXE in names and "Asteria64.msi" not in names:
        return download_from_setup_release(tag, dest, check)
    name = choose_asset_name(names)
    run(["gh", "release", "download", tag, "--repo", REPO, "--pattern", name + "*",
         "--dir", str(dest), "--clobber"])
    return dest / name


def redownloaded_parts(tag: str, prev: str) -> list:
    """前の版から上げる人が受け取り直す部品の、名前とバイト数。本体はいつも変わるので数えない。"""
    def parts(t):
        try:
            assets = json.loads(run(["gh", "api", f"repos/{DOWNLOADS_REPO}/releases/tags/{t}"]))["assets"]
        except subprocess.CalledProcessError:  # 配布用のリポジトリを使う前の版
            return {}
        return {a["name"]: a for a in assets if a["name"].endswith(".msi") and a["name"] != "Asteria64.msi"}
    old = parts(prev)
    return [(name, a["size"]) for name, a in parts(tag).items() if name in old and a["digest"] != old[name]["digest"]]


def as_tuple(v: str):
    return tuple(int(x) for x in v.split("."))


def product_release_pair(releases, requested="", listing_truncated=False):
    """モデル専用releaseとdraftを除き、製品タグ同士でMSIの版を比較する。"""
    pattern = re.compile(r"v\d+\.\d+\.\d+(?:-(?:beta|rc)\.\d+)?")
    products = [r for r in releases
                if not r.get("isDraft", False) and pattern.fullmatch(r["tagName"])]
    tag = requested or next((r["tagName"] for r in products if r.get("isLatest")), "")
    tags = [r["tagName"] for r in products]
    if not tag or tag not in tags:
        raise ValueError("公開済みの製品タグが取得一覧にない。モデル専用release/draftはMSI検査の対象外")
    index = tags.index(tag)
    previous = tags[index + 1] if index + 1 < len(tags) else ""
    if not previous and listing_truncated:
        raise ValueError("取得範囲の末尾に達したため、前の製品releaseがないとは確認できない")
    return tag, previous


class Checks:
    """確かめた結果を OK / NG で出し、1 つでも NG があったかを覚える。"""

    def __init__(self):
        self.ok = True

    def __call__(self, cond: bool, msg: str):
        print(("OK  " if cond else "NG  ") + msg)
        self.ok = self.ok and cond


def check_generator(root, check, required=False, identity=None):
    """同梱モデルの自己申告を信用せず、検証用ソースの固定SHAと照合する。"""
    if identity is None:
        manifest = pathlib.Path(__file__).resolve().parents[2] / "training/contrastive/native_generator.json"
        identity = json.loads(manifest.read_text(encoding="utf-8"))
    model = root / identity["filename"]
    metadata = root / "native_generator.json"
    if not required and not model.exists() and not metadata.exists():
        return  # 追加モデル導入前の公開版も検証可能にする。
    check(model.is_file(), "同梱: " + model.name)
    check(metadata.is_file(), "同梱: native_generator.json")
    if metadata.is_file():
        try:
            packaged = json.loads(metadata.read_text(encoding="utf-8"))
        except (ValueError, UnicodeError):
            packaged = None
        check(packaged == identity, "追加生成モデルの固定情報が検証ソースと一致")
    models = {identity["filename"]: identity["sha256"], **identity.get("base_models", {})}
    for name, expected in models.items():
        path = root / name
        check(path.is_file(), "固定モデルの同梱: " + name)
        if path.is_file():
            with path.open("rb") as stream:
                got = hashlib.file_digest(stream, "sha256").hexdigest()
            check(got == expected, "モデルSHA-256が評価対象と一致: " + name)


def check_collocations(root, check, required=False, identity=None):
    """原データとmanifestを同時に差し替えても固定した採用データとは認めない。"""
    if identity is None:
        path = pathlib.Path(__file__).resolve().parents[2] / 'training/collocations/sources.json'
        identity = json.loads(path.read_text(encoding='utf-8'))
    names = ('fast_collocations.txt', 'fast_collocations.json', 'NOTICE-fast-collocations.txt')
    if not required and not any((root / name).exists() for name in names):
        return  # 導入前の公開版を引き続き検証する。
    for name in names:
        check((root / name).is_file(), '連語データ同梱: ' + name)
    if not all((root / name).is_file() for name in names):
        return
    data = (root / names[0]).read_bytes()
    expected = identity['result_sha256']
    check(hashlib.sha256(data).hexdigest() == expected, '連語SHA-256が比較対象と一致')
    try:
        metadata = json.loads((root / names[1]).read_text(encoding='utf-8'))
        valid = (metadata['result_sha256'] == expected and
                 metadata['filename'] == names[0] and
                 metadata['source'] == identity['source'] and
                 metadata['revision'] == identity['revision'] and
                 metadata['corpus_sha256'] == identity['sample_sha256'] and
                 metadata['evaluation_labels_used'] is False and
                 metadata['combined_entries'] == len(data.splitlines()))
        notice = (root / names[2]).read_text(encoding='utf-8')
        attribution = all(value in notice for value in
                          ('CC BY-SA 4.0', identity['source'], identity['revision'], expected))
        if 'usage_source' in identity:
            usage = identity['usage_source']
            valid = valid and metadata.get('usage_source') == usage
            attribution = attribution and all(value in notice for value in
                (usage['repository'], usage['tag'], usage['usage_sha256'], usage['cforms_sha256'],
                 'BSD-2-Clause', 'Hiroyuki Komatsu', 'Shoji Ogura', 'Tsuyoshi Horo'))
    except (ValueError, KeyError, TypeError, UnicodeError):
        valid = attribution = False
    check(valid, '連語manifestの出典・学習区間・結果SHAが固定情報と一致')
    check(attribution, '連語の帰属・ライセンス・変更対象の表示')


def check_short_lexicon(root, check, required=False, identity=None):
    """配布候補のTSV・原生成記録・全帰属をソース固定のSHAへ照合する。"""
    if identity is None:
        path = pathlib.Path(__file__).resolve().parents[2] / 'training/lexicon/package.json'
        identity = json.loads(path.read_text(encoding='utf-8'))
    files = identity['files']
    if not required and not any((root / f['name']).exists() for f in files):
        return  # 追加辞書を持たない過去の公開版も検証できる。
    for f in files:
        path = root / f['name']
        check(path.is_file(), '短文語彙の同梱: ' + f['name'])
        if path.is_file():
            check(path.stat().st_size == f['bytes'] and
                  hashlib.sha256(path.read_bytes()).hexdigest() == f['sha256'],
                  '短文語彙の固定サイズ/SHA: ' + f['name'])


def check_contents(msi: pathlib.Path, work: pathlib.Path, check: Checks, require_generator=False,
                   require_collocations=False, require_short_lexicon=False):
    """MSI の大きさと、展開した同梱物・入れない物・実行ファイルの版を確かめる。"""
    size = msi.stat().st_size
    check(size <= MAX_MSI_BYTES, f"大きさ {size / 2**30:.2f} GiB ≦ {MAX_MSI_BYTES / 2**30:.1f} GiB(上限 2 GiB)")
    ver = msi_version(msi)
    ext = work / "ext"
    shutil.rmtree(ext, ignore_errors=True)
    subprocess.run(["msiexec", "/a", str(msi), "/qn", f"TARGETDIR={ext}"], check=True)
    # v3.0.0 から導入先は Asteria、IME の DLL は版ごとの名前(docs/adr/0072)。それより前は Kotori。
    root = ext / "PFiles" / "Asteria"
    if not root.exists():
        root = ext / "PFiles" / "Kotori"
    for name in BUNDLED:
        if root.name == "Asteria" and name == "mozc_tip64.dll":
            continue
        check((root / name).exists(), f"同梱: {name}")
    if root.name == "Asteria":
        for bits in ("64", "32"):
            name = f"mozc_tip{bits}-{ver}.dll"
            check((root / name).is_file(), f"同梱(版ごとの名前): {name}")
            check(not (root / f"mozc_tip{bits}.dll").exists(), f"版のない名前の DLL を入れない: mozc_tip{bits}.dll")
        check(not (ext / "PFiles" / "Kotori").exists(), "旧名の導入先(Kotori)を作らない")
    models = [root]
    if msi.with_name(MODELS_MSI).exists():
        models.append(work / "ext-models" / "PFiles" / "Asteria")
        shutil.rmtree(work / "ext-models", ignore_errors=True)
        subprocess.run(["msiexec", "/a", str(msi.with_name(MODELS_MSI)), "/qn", f"TARGETDIR={work / 'ext-models'}"], check=True)
    for name in MODELS:
        check(any((r / name).exists() for r in models), f"AI のモデル: {name}")
    check_generator(root, check, require_generator)
    check_collocations(root, check, require_collocations)
    check_short_lexicon(root, check, require_short_lexicon)
    for name in ABSENT:
        check(not (root / name).exists(), f"入れない: {name}")
    # VC++ の実行時ライブラリを exe の中に入れてあるか(+crt-static の付け忘れ)。頼っていると、その DLL を見つけられない場所では
    # 起動しない(v5.13.0 の前の Sandbox の試験で見つけた。0xC0000135)。
    updater = root / "asteria_updater.exe"
    check(updater.exists() and b"vcruntime140" not in updater.read_bytes().lower(), "更新役は 1 つのファイルだけで動く")
    fv = ps(f"(Get-Item '{root / 'mozc_server.exe'}').VersionInfo.FileVersion")
    check(fv == ver, f"mozc_server.exe の版 {fv} = ProductVersion")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("tag", nargs="?", default="")
    ap.add_argument("--work", default=r"D:\Asteria\builds\check-release")  # Asteria: 置き場は D:\Asteria(C ドライブに 1.5 GB を落とさない)
    ap.add_argument("--local", default="", help="手元の MSI の中身だけを確かめる(ハッシュと前の版は見ない)")
    ap.add_argument("--previous-local", default="", help="比較する公開済みMSI。--localと併用し、ProductVersionの先頭3項目で更新可能か確認する")
    ap.add_argument("--require-generator", action="store_true", help="新リリースの学習済み追加モデルを必須とする")
    ap.add_argument("--require-collocations", action="store_true", help="固定した初期連語と出典の同梱を必須とする")
    ap.add_argument("--require-short-lexicon", action="store_true", help="最終比較済み短文語彙と全帰属の同梱を必須とする")
    args = ap.parse_args()
    if args.previous_local and not args.local:
        ap.error("--previous-local requires --local")
    check = Checks()
    work = pathlib.Path(args.work).resolve()
    if args.local:
        msi = pathlib.Path(args.local).resolve()
        if args.previous_local:
            ver = msi_version(msi)
            previous = msi_version(pathlib.Path(args.previous_local).resolve())
            check(as_tuple(ver)[:3] > as_tuple(previous)[:3],
                  f"ProductVersion {ver} > 公開済みMSI({previous})(先頭 3 つで比べる)")
        if check.ok:
            check_contents(msi, work, check, args.require_generator,
                           args.require_collocations, args.require_short_lexicon)
    else:
        releases = json.loads(run(["gh", "release", "list", "--repo", REPO,
                                   "--limit", str(RELEASE_LIST_LIMIT),
                                   "--json", "tagName,isLatest,isDraft"]))
        tag, prev = product_release_pair(releases, args.tag,
                                         listing_truncated=len(releases) == RELEASE_LIST_LIMIT)
        shutil.rmtree(work, ignore_errors=True)
        msi = download(tag, work / tag, check)
        want = msi.with_name(msi.name + ".sha256").read_text().split()[0]
        got = hashlib.sha256(msi.read_bytes()).hexdigest()
        check(got == want, f"SHA-256 {got[:16]}…")
        assets = json.loads(run(["gh", "api", f"repos/{REPO}/releases/tags/{tag}"]))["assets"]
        check_versioned_asset(assets, tag, got, check)
        ver = msi_version(msi)
        if prev:
            prev_ver = msi_version(download(prev, work / prev))
            check(as_tuple(ver)[:3] > as_tuple(prev_ver)[:3],
                  f"ProductVersion {ver} > {prev}({prev_ver})(先頭 3 つで比べる)")
            for name, size in redownloaded_parts(tag, prev):
                print(f"注意  {name} が {prev} と違う部品。上げる人は {size / 2**20:.0f} MB を受け取り直す。"
                      "材料を変えていないなら、自動更新で配る前に原因を調べる(mozc/tools/parts.py)")
        else:
            print(f"--  ProductVersion {ver}(比べる前の版がない)")
        check_contents(msi, work, check, args.require_generator, args.require_collocations,
                       args.require_short_lexicon)
    print("すべて OK" if check.ok else "確かめに失敗した項目がある")
    return 0 if check.ok else 1


if __name__ == "__main__":
    sys.exit(main())
