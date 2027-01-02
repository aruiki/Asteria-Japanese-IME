# 開発の手引き

環境の作り方、毎日使うコマンド、PR とリリースの出し方。規約は `AGENTS.md`、現状は `docs/HANDOFF.md`。
**今の製品は Mozc 版**(1 章)。2 章以降は Rust(`crates/`)。Rust の役目は、Mozc から呼ぶエンジンの DLL
(`asteria-engine`・`asteria-engine-ffi`)と評価(`asteria-ime-eval`)。Rust の TIP・候補の窓・サーバー(`frontends/`、
`asteria-tip-win` など)は凍結(docs/adr/0093)。

## 1. Mozc 版(現在の製品)

### 1.1 環境(Windows)

1. Git for Windows(`git config --global core.autocrlf false`)、GitHub CLI(`gh`)。
2. Visual Studio 2022 Build Tools の「C++ によるデスクトップ開発」。
3. Python 3(評価の道具)、Bazelisk(`winget install Bazel.Bazelisk`)。
4. このリポジトリ(`git clone --recurse-submodules https://github.com/aruiki/Asteria-Japanese-IME.git`)。

### 1.2 Mozc の作業ツリーを作る

変更は、パッチを当てた Mozc の作業ツリーで書く。パスは短い所に置く(例 `C:\Users\<名前>\mz`。
`mozc/tools/` の道具の既定もここ)。

```sh
git clone https://github.com/google/mozc.git ~/mz
cd ~/mz && git checkout <.github/workflows/mozc-windows.yml の MOZC_COMMIT>
for p in <リポジトリ>/mozc/patches/*.patch; do git apply --whitespace=nowarn "$p"; done
cd src && python build_tools/update_deps.py && python build_tools/build_qt.py --release --confirm_license
```

追加生成モデルは `python training/contrastive/fetch_generator.py --out <Mozc>/src/data/asteria` で固定SHAを検査して配置する。公開前のローカル候補では `--source <GGUF>` を指定する。元モデル3件に加え、このモデルと `native_generator.json` がMSIビルドの必須入力になる。生成されたMSIは `check_release.py --local <MSI> --require-generator --work <専用出力先>` で展開し、モデルの実バイトと固定情報を確認する。

モデルは `src/data/asteria/` に置く(zenz-v2.5-small・medium、TinySwallow-1.5B。作り方は
`training/zenz/`・`training/llm/`、またはインストール先からコピー)。

通常変換の追加連語もビルド前に生成する。`python -X utf8 training/collocations/stage.py --baseline <Mozc>/src/data/dictionary_oss/collocation.txt --out <新規出力先>`を実行し、出力直下の`fast_collocations.txt`、`fast_collocations.json`、`NOTICE-fast-collocations.txt`を`<Mozc>/src/data/asteria/`へ置く。固定区間の取得とSHA検査、出典は[連語の手順](../training/collocations/README.md)。MSIの確認へ`--require-collocations`を加える。生のコーパス/辞書をGitへ追加しない。

### 1.3 ビルドと確かめ方

Git Bash では Bazel のターゲットの前に `MSYS_NO_PATHCONV=1` を付ける(`//` が書き換えられるため)。

| やること | コマンド(`~/mz/src` で) |
| --- | --- |
| 変換器だけ(評価用、数分) | `MSYS_NO_PATHCONV=1 bazelisk build //converter:converter_main --config release_build --define=asteria_name_lexicon=true` |
| 設定画面だけ | `MSYS_NO_PATHCONV=1 bazelisk build //gui/tool:mozc_tool --config release_build` |
| MSI(20 分ほど) | `MSYS_NO_PATHCONV=1 bazelisk build package --config release_build --define=asteria_name_lexicon=true`(`bazel-bin/win32/installer/Mozc64.msi`) |
| 単体テスト | `MSYS_NO_PATHCONV=1 bazelisk test //rewriter:lm_rewriter_test //base:asteria_diagnostics_test //session:session_test --config release_build` |
| 製品のプログラム | `MSYS_NO_PATHCONV=1 bazelisk build //gui/tool:mozc_tool_win //renderer/win32:win32_renderer_main //server:mozc_server_win //win32/broker:mozc_broker_main //win32/cache_service:mozc_cache_service //win32/tip:mozc_tip64 //win32/tip:mozc_tip32 //win32/custom_action --config release_build`(PR では MSI を作らないので、取り込む前に手元で組み立てる。テストだけでは、画面のプログラムが組み立てられないことに気づけない) |

`--define=asteria_name_lexicon=true` は新しい固有名詞の辞書(製品と同じ)。先に `python -X utf8 mozc/tools/stage_ut_lexicon.py --mozc-src ~/mz/src --out ~/mz/src/data/kotori` で `data/kotori/name_lexicon.tsv` を置く(短文の語彙を置いた後)。AI のエンジンの辞書を手元で作るときも、同じファイルを `data/dict-src/mozc/` に写す。

単漢字の一覧にない字(JIS 第 3 水準など)は `python -X utf8 mozc/tools/gen_single_kanji_extra.py --mozc-src ~/mz/src` が作る。パッチを当てた後に 1 回
実行する。ないとビルドが止まる。

`mozc/tools/setup_mozc_tree.ps1` は、この 2 つを `-AsteriaRef` の版の道具で作って置く。木を作った後で足す語の一覧(`word_additions.tsv`・
`name_additions.tsv`)を変えたら、`stage_ut_lexicon.py` で作り直す。MSI にだけ要る `asteria_engine.dll`・`asteria_system.dict`・`asteria_updater.exe` は
置かない。ワークフロー(`mozc-windows.yml`)の「AI の選び直しのエンジンと辞書を作る」と同じコマンドで作り、`data/kotori/` に置く。

評価と計測はリポジトリで(`eval/fetch.sh` で AJIMEE-Bench を取得しておく)。変換器とモデルの場所は
`ASTERIA_CONVERTER_MAIN`・`ASTERIA_INSTALL_DIR`、または環境変数(`mozc/README.md` の一覧)で変える。

| やること | コマンド |
| --- | --- |
| 精度(3 品質 × 4 セット) | `mozc/tools/eval_all.sh ~/mz/src/bazel-bin/converter/converter_main.exe` |
| 精度(最終評価用、調整に使わない) | `python mozc/eval_baseline.py --context --data eval/sets/asteria-heldout.json <converter_main>` |
| GPU の負荷 | `python mozc/tools/cost_bench.py` |
| ノート PC(GPU なし)の Space | `python mozc/tools/space_latency.py KOTORI_LM_DEVICE=cpu` |
| 負荷試験 | `python mozc/tools/stress_test.py`(`KOTORI_LM_DEVICE=cpu` でも) |
| 予測 | `python mozc/eval_predict.py <converter_main> --data eval/sets/asteria-predict.json --warm 1` |
| 性能表 | `python mozc/tools/perf_table.py`(`docs/PERFORMANCE.md`) |
| 設定画面の画像 | `mozc/tools/sandbox_upgrade_test.ps1 -New <本体の MSI> -Out <結果のフォルダ>` が、使い捨ての Windows の中で 5 ページを撮る。入っている版の画面だけなら `python mozc/tools/capture_window.py "C:/Program Files (x86)/Asteria/mozc_tool.exe" --mode=config_dialog out.png`(新しい版の画面を使っている PC で開くと、動いている変換サーバーが起動し直される) |

### 1.4 パッチを作り直して PR にする

```sh
git clone --bare --no-hardlinks --dissociate <google/mozcの作業ツリー> <独立した基点clone.git>
unset MSYS_NO_PATHCONV MSYS2_ARG_CONV_EXCL
bash mozc/tools/make_patches.sh <Mozcの作業ツリー> <独立した基点clone.git>
```

0002・0003 を作業ツリーから作り直し、素の Mozc に 0001〜0003 が順に当たるかまで確かめる。同じツリーをソースと基点へ指定せず、実行中のBazelを止め、TMPDIRは専用scratch領域へ指定する。reset/cleanはその中のcloneだけで行う。パッチは手で直さない。基点の`objects/info/alternates`が残るcloneは外部objectへの参照を継承するため、`--dissociate`で実体を揃え、元コミットのtreeを読めることを確認する。
どのファイルが何のためかは `mozc/patches/README.md`。

### 1.5 リリース

2026-10-21の利用者指定により、正式v2.0.0もコード署名は必須としない。実署名状態・SHA・対応ソース・同じMSIの実入力検査を明示する。正式版としての公開と製品全体の完成判定は区別する。

組み立ては 1 回だけにする(docs/adr/0130)。main の組み立てで作った MSI を試験し、その MSI をそのまま公開する。

1. 版(`mozc/VERSION`)を上げて main にマージする。「Mozc (Windows)」が MSI を作り、単体テストと、導入した MSI の実入力の検査を回す(約 37 分)。
2. その実行の番号で、MSI を試験する。
   - アプリの表: `gh workflow run app-matrix.yml -f run_id=<番号>`(MultiType をオンにした表は `-f multitype=true` も付ける)。文字の消失・二重入力・
     クリックのずれ・入力モードに × がないことを見る。キーとマウスを送る道具なので、普段の PC では動かさない(道具の側でも止まる)。
   - 前の版からの入れ替え: `mozc/tools/sandbox_upgrade_test.ps1`。
   不具合が見つかったら、直して main にマージし、新しい組み立てで試験し直す。
3. 試験が通ったら、同じ番号を `from_run` に書いて公開する。組み立て直さない。

   `gh workflow run mozc-windows.yml --ref main -f channel=stable -f from_run=<番号>`

   始めに `mozc/tools/tested_build.py` が、その MSI を公開してよいか確かめる。main の組み立てが成功していて、その後の main に MSI の中身に関係する
   変更がないこと。説明文と道具だけの変更はあってもよい。だめなら、何も公開せずに止まる。リリースのタグは、組み立てたコミットに付く。
   `from_run` を書かなければ、組み立ててから公開する。その MSI は試験したものとは別のファイルなので、公開した後に 2 の試験をやり直す。

   段階(docs/adr/0037)は `channel` で選ぶ。

   | channel | 版 | 公開 |
   | --- | --- | --- |
   | `beta`(既定) | `v<VERSION>-beta.N` | Latest |
   | `rc` | `v<VERSION>-rc.N` | プレリリース(Latest にしない) |
   | `stable` | `v<VERSION>` | Latest。リリースノートに「ベータ版」が残っていたら失敗する |

   表示名は `mozc/tools/release_name.py` が版・段階・日本時間の公開日の順に作る。
   例: `Asteria v1.1.0-rc.3 — リリース候補3（2026-10-09）`。タグと公開区分は変えない。
   GitHubのLatestはプレリリースを対象にしないため、試用版への案内はREADMEにも置く。

   版は `mozc/tools/release_tag.py` が `mozc/VERSION` と既にあるタグから決める(ビルドの前に決めるので、失敗は早い)。
   `v<VERSION>` の正式版を出した後は、`mozc/VERSION` を上げるまでどの段階も出せない。MSI の版(`version.bzl` の BUILD)は
   段階に関係なく実行番号で上がる。`mozc/release-notes.md` を本文にする。
   本文に書くのは**その版の変更だけ**。前の版の節は `docs/CHANGELOG.md` の先頭に移す(積み重なっていたら公開の前に失敗する)。
   最後の「Asteria-Setup.exe と公開」が Setup.exe(`mozc/bundle/build_bundle.ps1`)を作り、2 つの MSI を配布用のリポジトリ
   `aruiki/asteria-downloads` の `v<版>` に置いてから、本体のリリースを `Asteria-Setup.exe` と `checksums.txt` だけで出す
   (docs/adr/0091)。リリースは最後に作るので、途中で落ちても Setup.exe のない Latest は出ない。配布用のリポジトリに書くには、
   その Contents を読み書きできる fine-grained token を secret の `ASTERIA_DOWNLOADS_TOKEN` に置く。
   高速化と mitsume の MSI は、材料(`mozc/cuda-addon`、`mozc/mitsume-addon`、`training/mitsume`)が変わらない限り、
   `mozc/bundle/parts.json` に書いた版で公開したものをそのまま使う(作り直すと、更新する人が全員約 940 MB を受け取り直す)。
   材料を変えて公開したら、`python mozc/tools/parts.py pin <MSI の名前> v<版>` で表を書き直す。
   配布物を置く直前に、`mozc/tools/scan_release.py` が Setup.exe・MSI と中の exe・dll を Microsoft Defender で 1 つずつ調べる(docs/adr/0129)。
   検出されたら、何も公開せずに止まる。実行し直して通すのではなく、どのファイルが何という名前で検出されたかを見て原因を調べる。心当たりがなければ、
   公開を止めたまま Microsoft に問い合わせる(https://www.microsoft.com/en-us/wdsi/filesubmission の Software developer)。
   AI のモデルの MSI(`AsteriaModels64.msi`、docs/adr/0098)も同じ(材料は `mozc/models-addon` と `training/{zenz,genmai,llm}`)。
4. **`python mozc/tools/check_release.py [タグ]` を回す**(`checksums.txt` と Setup.exe、配布用のリポジトリの MSI のハッシュ、大きさ(1.8 GiB 以下)、
   前の版より版が上がっているか、同梱物、実行ファイルの版。rc はプレリリースなので、タグを指定する)。NG があればリリースノートに注意を書き、直した版を出す。設定画面は、公開の前の更新の試験(`sandbox_upgrade_test.ps1`)が撮る画像で見る。
   実機の確認項目は `docs/ACCEPTANCE.md`。

公開を確かめたら、新しい版が出たことを知らせ始める(docs/adr/0105)。ここまでは、公開ページを見に来た人にしか届かない。
`python mozc/tools/sign_update.py make v<版> --percent 10 --msi <check_release が受け取った Asteria64.msi>` で
署名した `notice.txt` を作り、`python mozc/tools/sign_update.py publish notice.txt` で置く。10 台に 1 台だけに通知が出る。
1 日待って不具合の報告がなければ、`--percent 100` で作り直して置く。不具合が見つかったら `sign_update.py stop`。
前の形の `update.txt` は二度と置かない(v5.13.0〜v5.15.0 が、画面なしで入れてしまう)。通しの試験は `mozc/tools/sandbox_update_notice_test.ps1`。
秘密鍵は公開に使う PC の TPM の中にだけあり、GitHub には置かない(予備の鍵の作り方は `sign_update.py` の冒頭)。

winget に載せる情報(docs/adr/0139)は、公開した `Asteria-Setup.exe` から作る。
`python mozc/tools/winget.py v<版> Asteria-Setup.exe --out <空のフォルダー> --change "変わったところ"` の後、`winget validate --manifest <できたフォルダー>` で確かめる。
microsoft/winget-pkgs に出すのは、メンテナが中身を見て認めてから。


### 1.6 手元の置き場(リポジトリの外)

開発用の PC では、Asteria のものを `D:\Asteria` にまとめる(2026-12-14。D ドライブを消した後に作り直した)。
ほかのプロジェクトは置かない。`mozc/tools/setup_mozc_tree.ps1` の既定もこの置き場。

| フォルダ | 中身 |
| --- | --- |
| `D:\Asteria\repo` | このリポジトリ(main)。作業は直接しない |
| `D:\Asteria\work\<名前>` | 作業ごとの枝(`git -C D:\Asteria\repo worktree add ...`) |
| `D:\Asteria\mozc\base` | Mozc の元(固定コミット + パッチ、LLVM・MSYS2・Qt、`src/data/kotori` のモデルと語彙)。`make_patches.sh` の基点 |
| `D:\Asteria\mozc\trees\<名前>` | Mozc の作業ツリー。`src/data/kotori` のモデル(2026-12-24 までに作ったツリーでは辞書も)は、`base` やほかのツリーとハードリンクで中身を共有している。差し替えるときは上書きせず、別の名前で置いてから名前を替える(上書きすると、ほかのツリーの中身まで変わる) |
| `D:\Asteria\builds` | テスト版の MSI、評価用のバイナリ(`bins\<名前>`) |
| `D:\Asteria\cache` | Bazel(`bazel`)と Cargo の一時保存 |
| `D:\Asteria\backup` | 利用者の学習データ・設定のバックアップ(消さない) |
| `D:\Asteria\logs` | ビルドとテストのログ |

モデル(zenz・genmai・TinySwallow)は導入済みの Asteria(`C:\Program Files (x86)\Asteria`)から写せる。
連語・短文語彙・固有名詞は 1.2・1.3 の道具で作る。

- `~/mz`: Mozc の作業ツリー(ビルドの出力を含めて数 GB)。
- `~/asteria-dev/`: 評価用のモデル(`models/`)、llama.cpp の公式ビルド(`tools/`)、変換用の Python 環境。
  中身は同じフォルダの README。

### 1.7 Mac 版(作業中。docs/adr/0128、カード 111)

Apple シリコンの Mac だけ。Windows 版と同じ Mozc に 0001〜0003 を当て、その上に `mozc/patches/mac/0004` を当てる。

1. 環境: Xcode 16 以降(入れた後に `sudo xcode-select -s /Applications/Xcode.app`、`sudo xcodebuild -license accept`、
   `sudo xcodebuild -runFirstLaunch`)、`brew install cmake bazelisk python@3.12`、Rust(stable)。
2. `mozc/tools/mac/setup_mozc_tree.sh` で、作業ツリー(既定は `~/mz`)・Qt・辞書・AI のモデル・dylib をそろえる。途中で止まったら、そのまま実行し直す。
   作業ツリーがあるとパッチは当て直さないので、`main` の 0001〜0003 が変わったら、別の場所に作り直す(`setup_mozc_tree.sh ~/mz-new`)。
3. `cd ~/mz/src && bazelisk build --config release_build --define=asteria_name_lexicon=true package` で `bazel-bin/mac/Asteria.pkg` ができる。署名は付かない。
   AI のモデルを除いた更新用は、`//mac:update_package` で `bazel-bin/mac/Asteria-update.pkg` ができる。
   **ヘッダー(`.h`)か `version.bzl` を変えたら、先に `bazelisk clean` する。** Bazel 9.0.2 と Xcode 27.3 では、読んだヘッダーの記録が
   空になり、ヘッダーだけの変更では作り直されない(版を変えても、中のプログラムが古い版のままだった。2027-01-01)。`--disk_cache` を付ければ、
   消した後でも 2〜3 分で作れる。
4. テスト: CI(`mozc-windows.yml`)の「テストする」の一覧から `//win32`・`//renderer/win32` を除き(`//win32/tip:asteria_refresh_test` は残す)、`//mac:mozc_imk_input_controller_test`・
   `//mac:keycode_map_test`・`//mac:renderer_receiver_test`・`//mac:asteria_text_area_test`・`//mac:asteria_mistake_mark_test`・`//mac:asteria_mark_window_test`・`//mac:asteria_proofread_test`・
   `//mac:asteria_multi_type_test`・`//renderer:asteria_window_position_macos_test`・
   `//renderer:candidate_view_macos_test`・`//gui/asteria_mac/settings_ui:settings_model_test` を足す。`//gui/asteria_mac` の `settings_test` と `settings_service_test` は、
   Qt の部品を探す場所の都合で `bazelisk test` では始まらない。`bazelisk build` してから、できたファイルを直接動かす(`QT_QPA_PLATFORM=offscreen`)。
   Asteria を入れた Mac では、`--test_env=KOTORI_MODEL_DIR=<空のフォルダー>` を付ける。付けないと、入れた AI のモデルが見つかり、AI がないときの
   `converter_test` と `session_test` が落ちる。
5. 評価: `KOTORI_MODEL_DIR` と `KOTORI_RUNTIME_DIR` を `~/mz/src/data/asteria_mac` に、`ASTERIA_ENGINE_DLL` をその中の `asteria_engine.dylib` に、`ASTERIA_ENGINE_DICT` を
   `asteria_system.dict` に向ける。`eval_baseline.py` は `KOTORI_LM_PRELOAD=0` を付ける(付けないと AI なしの点になる)。道具は Python 3.12 で動かす。
6. Mozc の変更は `mozc/tools/mac/make_patch.sh` で 0004 に書き出す。0004 を手で編集しない。

#### pkg を作って公開する(docs/adr/0144)

1. 手元で、GitHub と同じ組み立てと試験をする: `mozc/tools/mac/build_pkg.sh <作業ツリー> <出力>`。上の 3 と 4 に当たることを全部して、できた pkg の中身も確かめる。
   `BAZEL_DISK_CACHE=$HOME/.cache/asteria-bazel` を付けると、次から早い。
2. GitHub で作る: `gh workflow run mozc-macos.yml --ref main`。終わると、実行の結果の Artifacts に `Asteria.pkg` ができる。公開はされない。
3. その pkg を Mac に入れて、AI の変換とアプリでの入力を確かめる。
4. 確かめた実行の番号で公開する: `gh workflow run mozc-macos.yml --ref main -f from_run=<番号>`。`mac-v<VERSION>-beta.N` の Pre-release ができる。Latest にはならない。
   本文は `docs/release-notes-mac.md`。公開の前に、その版で変わったことを書いておく。

#### 新しい版が出たことを知らせる(docs/adr/0145)

公開した後に行う。署名する人(Mac 版を作っている人)と、置く人(メンテナ)は別。

1. 署名する人が、試した pkg で作る: `python3.12 mozc/tools/mac/sign_notice.py make mac-v<VERSION>-beta.N --pkg <試した Asteria.pkg> --key <鍵のファイル> --percent 100 --change "変わったところ"`。
   公開中の pkg と SHA-256 が違えば止まる。鍵の合い言葉を入れると `mac-notice.txt` ができる。
2. メンテナが置く: `python mozc/tools/mac/sign_notice.py publish mac-notice.txt`。署名を確かめてから、`aruiki/asteria-downloads` の `update` に置く。ここで知らせ始める。
3. 不具合が見つかったら `python mozc/tools/mac/sign_notice.py stop`。

通しの試験は `python3.12 mozc/tools/mac/test_update_notice.py`(偽の置き場所と、試しの鍵を使う)。

受け取った pkg がこのリポジトリで作られたかは、`gh attestation verify Asteria.pkg --repo aruiki/Asteria-Japanese-IME` で確かめられる。

Bazel が「macOS 10.11 の SDK がない」「XCTest.h がない」と言うのは、Xcode を入れる前の調査結果が残っているとき。`bazelisk shutdown` の後に
`bazelisk fetch --configure --force` を実行する。

## 2. Rust: 環境を作る

### Windows(IME を実際に動かすならこちら)

1. Git for Windows(Git Bash が入る)。`git config --global core.autocrlf false` を推奨。
2. Visual Studio 2022 Build Tools の「C++ によるデスクトップ開発」(MSVC、Windows SDK、CMake が入る)。
3. Rust: <https://rustup.rs>。`rust-toolchain.toml` があるので、リポジトリで `cargo` を動かすと
   必要な版が入る。MSRV の確認用に `rustup toolchain install 1.80`。x86 の TIP を作るなら
   `rustup target add i686-pc-windows-msvc`。
   Windows では **MSVC のツールチェーン**を使う(`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`)。gnu では
   llama.cpp のリンクで `dlltool` が見つからず落ちる。`cmake` が PATH にないときは VS Build Tools の
   `Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin` を足す。
4. just: `cargo install just`(または `winget install Casey.Just`)。
5. 取得:

   ```sh
   git clone --recurse-submodules https://github.com/aruiki/Asteria-Japanese-IME.git
   cd Asteria-Japanese-IME
   ```

   すでに clone してあるなら `git submodule update --init`(`third_party/llama.cpp` が要る)。

### Linux

Rust・just・CMake・C/C++ コンパイラ(gcc か clang)・git があればよい。Windows のコードの確認には
6 章を使う。

## 3. Rust: 毎日使うコマンド

| コマンド | 中身 |
| --- | --- |
| `just ci` | フォーマット確認、clippy(警告はエラー)、全テスト。**PR の前に必ず通す** |
| `just check` | `just ci` に加えて MSRV(1.80)の確認。Linux ではさらに Windows 向け clippy |
| `just fmt` | フォーマットを直す |
| `just dict` | 辞書のソースを取得して `target/asteria/system.dict` を作る(初回は数分) |
| `just repl` | 読みを入れて変換結果と候補を見る |
| `just eval` | AJIMEE-Bench でラティス単体の精度を測る |
| `just zenz` | zenz-v2.5-small を取得して GGUF にする(Python と PyTorch が要る、ADR 0007) |
| `just eval-lm` / `just bench-lm` | LM リランクの精度 / 遅延を測る |
| `just tip` | (Windows)TSF TIP を x64 でビルドする |
| `just notices` | 配布物に同梱する `THIRD_PARTY_NOTICES.txt` を作る(cargo-about が要る、REQ-16-1) |
| Actions の「Release」 | Windows 版の zip を作って最新のリリースにする(`frontends/windows/README.md`) |

1つのクレートだけ試すときは `cargo test -p asteria-session` のようにする。

AI の選び直しの精度は `cargo run --release -p asteria-ime-eval -- run ...`(中身は `asteria-engine` の `Engine::choose`。
Mozc から DLL で呼ぶものと同じ)。基準値と測り方は docs/verification/engine-vs-ai-20261130.md と
engine-ffi-parity-20261130.md。

## 4. 作業の流れ

作業順序・記録・PR・統合の規約は [AGENTS.md](../AGENTS.md) を参照する。この手引きには環境と実行コマンドを置き、同じ手順を重複管理しない。現行Mozc版の確認は1.3、Rustの確認は3章を使う。

## 5. 凍結した Rust の TIP: Windows で IME を動かして試す

`frontends/windows/README.md` を見る。サーバーのログを見たいときは、IME を使う前に
`target\release\asteria-server.exe --dict target\asteria\system.dict` を手で起動しておく
(TIP は既存のサーバーにつなぐ)。

## 6. Rust: Linux で Windows のコードを確かめる

- Rust の Windows 向けコード: `ASTERIA_LM_NO_NATIVE=1 cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings`
  (`rustup target add x86_64-pc-windows-gnu` が要る。`just check` が実行する)。
- C++(TSF TIP): mingw ではヘッダが足りない。`cargo install xwin` のあと
  `xwin --accept-license --arch x86_64,x86 splat --output <置き場所>` で Windows SDK を取り、
  `clang --driver-mode=cl --target=x86_64-pc-windows-msvc /std:c++20 /W4 /WX /utf-8 /permissive- -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH /imsvc <SDK>/crt/include /imsvc <SDK>/sdk/include/{ucrt,um,shared}` でコンパイルし、
  `lld-link` でリンクする。Rust の静的ライブラリは
  `RUSTFLAGS="-C target-feature=+crt-static" cargo rustc -p asteria-client --release --target x86_64-pc-windows-msvc --crate-type staticlib` で作る
  (`cargo build` は cdylib のリンクに link.exe を要するので Linux では失敗する)。
- どちらも最終的な正は CI の windows ランナー。

## 7. 困ったとき

- まず `docs/HANDOFF_HISTORY_20261012.md` の「はまりどころ」を見る。
- 設計・配布方針の判断は ADR に記録する。通常の修正は既存カードと PR で追跡し、検証結果は verification にまとめる。
- 仕様と矛盾するときは、実装を止めて Issue を立てる。`docs/SPEC.md` はメンテナの承認なしに変えない。

### ローカル候補の更新可能な版

普段のPCの導入版だけでなく、公開済み製品MSIの版とSHAを確認する。内容検査の`--local <候補MSI>`へ`--previous-local <公開済みMSI>`を加えると、Windows Installerが比較するProductVersionの先頭3項目で更新を検査する。同じBUILDでREVISIONだけを増やしても合格にしない。2026-10-19の公開v1.1.3は実再取得したMSIで3.34.6431.100を確認しており、開発用6339候補は公開版からの更新に使わない。
