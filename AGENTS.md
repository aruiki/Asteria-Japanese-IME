# AGENTS.md

Asteria日本語入力を開発する AI エージェント(Claude Code、Codex など)向けの作業規約。人間の開発者にも当てはまる。

**最初に読む(この順)**: `docs/HANDOFF.md`(現状・次の作業)→ `docs/DEVELOPMENT.md`(環境・コマンド・リリース)→
`docs/tasks/README.md`(作業カード)→ 作業に関係する `docs/adr/`。仕様の全体は `docs/SPEC.md`。

## いまの製品と方針

- 2026-10-19の利用者指示: GPUのAIを主体とし、正常な準備・推論中は読みの表示と編集を続け、候補一覧とSpaceによる変換表示はAIの初回結果を待つ。Mozc候補の先出しへ戻さない。[ADR0067](docs/adr/0067-ai-first-candidate-publication.md)を参照する。

- 製品は **Mozc をベースにした Windows の IME**(docs/adr/0012)。google/mozc をコミットで固定して取得し、
  `mozc/patches/` のパッチで AI の変換(zenz-v2.5 の生成・採点、TinySwallow-1.5B の採点、入力中の予測)と
  設定画面、インストーラを加える。配布は GitHub Releases の `Asteria64.msi`。
- Rust(`crates/`)の役目は **AI で文を選び直すエンジンの DLL と評価の道具**(docs/adr/0093)。Mozc の `LmRewriter` が
  `asteria_engine.dll` を呼ぶ形に進めている(段 0〜4、`asteria-engine`・`asteria-engine-ffi`)。精度の伸びはこの選び直しの
  層から来ている(docs/verification/engine-vs-ai-20261130.md)。
- Rust の TSF TIP・候補の窓・`asteria-server`・設定アプリ(`asteria-tip-win`・`asteria-renderer`・`asteria-config` など)は
  **凍結**。v5.5.x で製品をこれらに置き換えたが、Windows との相性の不具合が続いたので Mozc の殻に戻す(ADR 0093)。
  機能は足さない(CI が緑のままであればよい)。
- 目標は「高品質版 Google 日本語入力」(docs/adr/0014)。利用者の2026-10-12指示により、内部の変換精度と実入力上の失敗発見を優先する。精度(Standard で
  AJIMEE-Bench 90% 以上)を保ち、万単位の入力シナリオで回帰・待ち時間・使い勝手も確かめる(docs/adr/0024〜0029)。
  変換の品質の設定はない(docs/adr/0097)。GPU(使える内蔵 GPU を含む)のある PC は genmai と LLM、GPU のない PC は mitsume で動かす。
- **メンテナは判断を任せている**。細かい確認は取らずに進め、結果と数値を報告する。止めるのは、仕様との矛盾、
  取り消せない操作、権限の都合で自分ではできない操作のときだけ。

## 作業の手順(毎回これに従う)

1. 利用者の現在の依頼と `docs/HANDOFF.md` を優先し、関連するカードの「読むもの」を読む。独立した新しい仕事は短いカードで追跡する。既存カード内の修正・検証のたびにカードを増やさない。
2. `main` から枝を切る(`git switch -c <種類>/<名前> origin/main`)。1 つの PR は 1 つの目的に絞る。
3. Mozc 版の変更は、Mozc の作業ツリー(`docs/DEVELOPMENT.md` の「Mozc 版」)で書いてビルドし、評価してから、
   `mozc/tools/make_patches.sh` でパッチを作り直してコミットする。パッチを手で編集しない。
   作業ツリーは `mozc/tools/setup_mozc_tree.ps1`(PowerShell から実行する。キャッシュ `D:/bazel-disk-cache-local` で
   差分だけなら数分)。**PR では CI の MSI は作らない**(2026-11-30 の利用者指示)。Mozc 版の変更は、ローカルのビルドと
   CI と同じ「テストする」の一覧の結果を PR 本文に貼る。
4. 確かめる(下の「確かめ方」)。数値が変わる変更は、**PR 本文に前後の比較を貼る**(REQ-14-2)。
5. 設計・配布方針が変わる判断は ADR に理由を書く。通常の不具合修正や検証の追記に新しい ADR は不要。測定結果と失敗原票への参照は verification にまとめ、カード・ADR・HANDOFF ではリンクする。
6. PR は `.github/pull_request_template.md` に沿い、変更に該当する確認だけを記載する。コミットは Conventional Commits、本文に関係する REQ ID。
7. PR のチェック(Rust など)が緑で、Mozc 版の変更ならローカルのビルドとテストが通っていればマージする(マージコミット。
   下の「はまりどころ」)。CI の MSI(「Mozc (Windows)」)は main に入った後に走る。落ちたらすぐ直す。カードを `docs/tasks/done/` に移し、
   `docs/HANDOFF.md` の現在の状況を更新する。過去の作業中段落を積み重ねない。
8. リリースの組み立ては 1 回だけにする。main の組み立てを試験し、通ったら、その実行の番号を `from_run` に書いて
   「Mozc (Windows)」を手動実行する。試験したものと同じ MSI が公開される(ADR 0130、手順は `docs/DEVELOPMENT.md` の 1.5)。試験の省略や MSI の改変はしない。

## 確かめ方(Mozc 版)

| 何を | 道具 | 基準 |
| --- | --- | --- |
| 精度(調整・回帰用) | `mozc/tools/eval_all.sh`(AJIMEE・慣用句・ニュアンス・日常) | 下がらないこと。Mozc より悪くなった問題を見る |
| 精度(最終評価用) | `eval_baseline.py --data eval/sets/asteria-heldout.json` | **調整に使わない**。報告にだけ使う(eval/README.md) |
| GPU の負荷 | `mozc/tools/cost_bench.py`(AI の稼働率) | GPU の使用率は他のアプリで揺れるので、計算の時間で比べる |
| Space の待ち・ノート PC | `mozc/tools/space_latency.py KOTORI_LM_DEVICE=cpu` | 固まらない。正解数も出る |
| 落ちない・待たせない | `mozc/tools/stress_test.py`(GPU と `KOTORI_LM_DEVICE=cpu`) | 異常終了なし、変換の最大が上限内 |
| 予測 | `mozc/eval_predict.py --warm 1`(`--suggest` で入力中の候補) | 当たり・節約文字数・外れ候補の割合 |
| 単体テスト | `bazelisk test //rewriter:lm_rewriter_test //base:asteria_diagnostics_test //session:session_test` | 通る(CI でも回る) |
| 設定画面 | 下の「更新の経路」の道具が、新しい版の 5 ページを上から下まで撮る(`settings-<ページ>-<何枚目>.png`)。画面だけを見るなら、`-Old` を付けずに本体の MSI だけを渡す(3 分)。使っている PC で新しい版の画面を開くと、動いている変換サーバーが起動し直される | 崩れない。倍率・ダークモード |
| アプリでの動き | `gh workflow run app-matrix.yml -f run_id=<「Mozc (Windows)」の実行の番号>`(`mozc/tools/app_matrix.py`。GitHub の使い捨ての Windows で、メモ帳・ブラウザーなどに打つ) | ×(いつも外れる)がない。△(たまに)は中身を見て、試験の揺れか製品の不具合かを分ける |
| アプリでの動き(main に入れる前) | `mozc/tools/sandbox_app_matrix.ps1`(手元で作った MSI を Windows Sandbox に入れ、同じ表のうち Sandbox にあるアプリに打つ。窓が開くので、使っている人には先に知らせる) | 同じ |
| 更新の経路(導入) | `mozc/tools/sandbox_upgrade_test.ps1 -Old <前の版> -New <新しい MSI か Setup.exe>`(Windows Sandbox) | 古い IME の登録・一覧の項目・「アプリ」の項目が残らず、新しい IME が一覧にある |

評価と調整の環境変数は `mozc/README.md` の一覧。性能表は `docs/PERFORMANCE.md`。

## 守ること

- 辞書・モデル・データセットはコミットしない(取得スクリプトと SHA-256 を置く)。ライセンスは `docs/licenses.md` と
  インストーラの使用許諾(`mozc/tools/gen_assets.py`)に書き足す。
- 実行時にネットワークへ出ない(モデルと実行環境は MSI に同梱)。例外は、新しい版があるかを確かめる `asteria_updater.exe`(署名した
  情報だけを使い、exe は受け取らない。docs/adr/0105。Mac 版の `asteria_updater` は docs/adr/0145)だけ。変換サーバー・IME の DLL・候補の窓・設定画面は通信しない。
- `docs/SPEC.md` は初期の案なので、実装に合わせて同じ PR で直してよい(2026-12-23 の利用者の指示。前は承認がある PR だけだった)。
  直したら、何をどう変えたかを PR 本文と報告に書く。向きに迷ったら ATOK に近づける(開発を支援した人の要望)。
- Windows 固有の変更は、手元の Windows か CI の Windows ランナーで確かめてからマージする。
- テストを消したり無効にしたりして CI を緑にしない。

## はまりどころ(AI が実際にはまったこと)

- **Git Bash のヒアドキュメントで `\\` が崩れる**: `python - <<'EOF'` の中に `"\\n"` や `D:\\bazel` を書くと、
  改行や制御文字(`\b`)に化けることがある。C++ やパスを書き換えるスクリプトは、Write でファイルに書いてから
  `python ファイル` で実行する。書き換えた後は制御文字がないか `grep -P '[\x08\x0c]'` で確かめる。
- **Bazel のターゲットが MSYS に書き換えられる**: Git Bash では `MSYS_NO_PATHCONV=1 bazelisk build //converter:converter_main ...`。
- **GPU の評価は 1 本ずつ流す**: 2 本を同時に流すと、時間の上限で採点が途中で切れ、答えが変わる。#397 では、混んでいるとき
  だけ正しくなる文を「直った」と書いてマージした(docs/verification/repeat-clause-20261223.md の「測り直し」)。
  直したはずの報告の文は、マージの前にもう一度、ほかに何も動いていないときに確かめる。使っている人がゲームをしている間も測らない
  (じゃまになり、数字も使えない。答えは同じでも、待ちの中央値が 141 → 203 ms に見えた。2026-12-24)。
- **打ち間違いの直しは `session_eval.py` で測る**: エンジンの補正は、打ったキーがあるときだけ動く。`converter_main` を使う道具
  (`eval_all.sh`・`eval_baseline.py`・`--session` のない `ab_suite.py`)はキーを渡さないので、直しも、正しい文の書き換えも出ない。
  問題には `romaji` を付け、正しく打った文の組も一緒に測る(docs/verification/typo-fix-20261223.md)。
- **報告の例は、頼まれた書き方と 1 字ずつ比べる**: 意味が合っていれば正解とする採点で「15 個のうち 14 個」と書いたが、
  報告者の書いた形とそのまま比べると 10 個だった(#396)。
- **実験中にビルドしない**: 走っている `converter_main.exe` を bazel が差し替えると、結果が混ざる。別のビルドが
  CPU を使っている間の時間の計測も揺れる(先に `tasklist` を見る)。
- **パッチを作り直す道具が Mozc の作業ツリーを壊した(2026-10-02)**: `make_patches.sh` が作業用の clone を作り直せず
  (別の作業ツリーで Bazel のサーバーが開いていた)、`&&` でつないだせいで止まらずに `~/mz` のまま続け、ファイルを自分自身に
  写して 13 個を空にした。今は 1 行ずつ確かめて止まる。`~/mz` 以外の所で Bazel を動かしたら `bazelisk shutdown` してから
  作り直す。壊れたときは、素の Mozc に main のパッチを当てた木から写して戻す(`git worktree add`)。
- **手元で作った版の辞書が、製品と違っていた(2026-12-24)**: `setup_mozc_tree.ps1` が `D:\Asteria\mozc\base` にあった古い名前の辞書を
  確かめずに写し、`-Snapshot` は名前の辞書を入れずにビルドしていた。今は、どちらもその版の製品と同じ辞書になる。2026-12-24 までに
  `-Snapshot` で保存した版は、新しく作った版と比べない(作り直してから比べる)。
- **作業ツリー ~/ag16 でのテスト**: `--repo_env=BAZEL_LLVM=C:/Users/aruik/mz/src/third_party/llvm` を付けないと、
  「absolute path inclusion(s) found」で止まる。Qt を使うテスト(`//gui/tool:asteria_support_reminder_test`・`//gui/config_dialog:asteria_dashboard_test`)は、
  CI と同じく PowerShell で `$env:PATH` に `third_party/qt/bin`、`QT_PLUGIN_PATH` に `third_party/qt/plugins` を入れ、
  `--test_env=PATH=… --test_env=QT_PLUGIN_PATH=… --test_env=QT_QPA_PLATFORM=offscreen` を付けて bazel で動かす
  (付けないと Qt の DLL が見つからず `Exit -1073741515`、設定画面のテストは止まったままになる)。
- **Windows の通知は結果を残す**: 一度も通知を出したことがない AUMID では `ToastNotifier.Setting` が 0x80070490 を返す。
  これを失敗として扱っていたため、応援のお願いは一度も出ていなかった(2026-11-02 に発見)。`qInfo` は製品では
  どこにも残らないので、見えない処理の結果はファイル(support-reminder.ini の `last_result` など)に書く。
- **CI と同じテストを全部回す**: Mozc の単体テストは `.github/workflows/mozc-windows.yml` の「テストする」の一覧を
  そのまま手元で回す。設定の既定値を変えたとき `session_handler_scenario_test` だけ回し忘れ、CI の MSI が作れなかった
  (2026-11-02)。
- **入力中の候補を作るのを止めると Space の結果が変わる**: 打鍵ごとの候補作り(`EngineConverter::Suggest` →
  `LmRewriter::RewriteSuggestion`)は、AI の先回りの変換と打ち間違いの補正を始めさせる役も持つ。窓を隠すだけなら
  出力(`FillOutput`)で隠す(docs/adr/0081)。見た目だけの変更でも、`session_eval.py` で前後の 1 番目を比べる。
- **Bazel の出力は読み取り専用**: `bazel-bin` からコピーしたファイルを上書きするときは `chmod u+w` してから。
- **積み重ねた PR のマージ**: 下の PR を `--delete-branch` でマージすると、上の PR が付け替えられずに閉じることが
  ある。先に上の PR の base を main に変えてからマージするか、一番上のブランチからまとめて出し直す。
  squash は積み重ねた PR で衝突を起こすので、マージコミットを使う。
- **CI を待たずにマージした(#125)**: `gh pr checks` は、push の直後はチェックがまだ 1 つも出ていない
  (「no checks reported」)。「pending がない」だけを見て待つと、CI が始まる前にマージしてしまう。チェックが
  出そろい、pending が 0、fail が 0 であることを確かめてからマージする(Asteria64.msi は PR では走らない)。
- **MSI の版**: リリースごとに `version.bzl` の BUILD を上げている(カード 22、35)。同じ版の MSI を上書きしても
  ファイルは入れ替わらない。Mozc の `mozc_version.py` は `BUILD = <数>` の数しか読まない(足し算は無視される)。
  CI のログで書き換えが成功していても、**出来上がった MSI の ProductVersion で確かめる**(beta.5 で見落とした)。
- **内蔵 GPU は既定で AI に使う(2026-12-14 から)**: 専用 GPU(VRAM 3 GiB 以上)があればそれを、なければ共有メモリ 3 GiB 以上の内蔵 GPU を使い、品質・LLM・時間の上限は専用 GPU と同じにする(docs/adr/0078)。設定は `asteria_use_integrated_gpu`(既定オン。前の `kotori_use_integrated_gpu` は保存済みのオフが残るので使わない)。Low(CPU)はどちらの GPU もない PC だけ。
- **v5.5.0 で Mozc 版が古い状態に戻っていた(2026-11-30 に発見)**: Rust 版への置き換えのコミットで、`mozc/patches/` が
  v5.1〜5.2 ごろの中身に、`mozc/tools/`・`training/`・`eval/imebench/` の一部が消えていた。新しいコードは 1 行もない
  (docs/verification/patch-0002-audit-20261130.md)。v5.4.0 に戻した(#263)。大きな置き換えの後は、**最後に公開した版との
  差を、パッチ・道具・`.github/workflows/` の全部で**比べる。`mozc-windows.yml` だけ戻して導入の確認のワークフローを
  戻し忘れ、MSI の CI(1 時間半)をもう 1 回走らせた。
- **PR の MSI のビルドは、Bazel の保存がないと 1 時間半かかる**: PR ごとの Rust のキャッシュが 10 GB の上限を埋めて、
  Bazel の保存(2.7 GB)を押し出していた。Rust の保存は main だけ、Bazel は PR でも保存する(#264)。CI を待つ間は
  別の作業を進める。
- **GitHub の保存の合計が 10 GB を超えると、公開が急に長くなる**: 使わなくなった結果を消さずに足し続けた Bazel の保存が
  8.7 GB になり、Qt(作り直しに 16〜26 分)と AI のモデルの保存が消えていた(2026-12-24)。今は、その回に使わなかった結果を
  保存の前に消す(`mozc/tools/prune_disk_cache.py`)。Bazel は約 1.6 GB、合計は約 5.8 GB になった。大きさは
  `gh cache list --limit 100 --sort size_in_bytes` で見る。新しい保存を足すときは、合計が上限に収まるかを先に数える。
- **配る DLL を CI の実行機の CPU 向けに作らない(v5.12.0)**: mitsume-engine の CMake が `GGML_NATIVE ON` を固定していて、
  `mitsume_ggml.dll` が CI の実行機(AVX-512 あり)向けに作られた。AVX-512 のない CPU(Ryzen 7 5700X など)で変換サーバーが
  起動のたびに不正な命令(0xC000001D)で落ち、入力が止まった。CI のテストは実行機で走るので通り、手元の確認は手元で作った
  DLL を使っていたので見逃した。今は AVX2 向けに作り(`training/mitsume/mitsume-engine-windows.patch`)、CI が AVX-512 の
  命令(zmm)を数えて止める。上流のパッチを作り直すときは、きれいな clone に当ててから作る(手元の clone に当たっていない
  部分が落ち、v5.12.1 の最初のビルドが失敗した)。出す前の確認は、**CI で作った部品**をこの PC に入れて行う。
  インストール先に壊れた DLL があると手元の `session_test` も落ちる(`--test_env=KOTORI_MODEL_DIR=…` で別の場所を指す)。
- **次のリリースの版**: v5.5.0〜5.5.2 のタグ(Rust 版)があるので、Mozc 版を出すときは `mozc/VERSION` を 5.6.0 以上にする。
- **この PC の Rust**: 既定のツールチェーン(gnu)は `dlltool` がなく llama.cpp でリンクが落ちる。
  `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc` を使い、CMake は VS Build Tools のもの(`Common7/IDE/CommonExtensions/
  Microsoft/CMake/CMake/bin`)を PATH に足す。worktree では `git submodule update --init third_party/llama.cpp`。
- 旧 Rust 版の CI でだけ落ちるテスト、CRLF、UNIX ソケットのパス長などは `docs/HANDOFF_HISTORY_20261012.md` の「はまりどころ」。

## コーディング規約

- Mozc のパッチ(C++): Mozc の書き方に合わせる(Google C++ スタイル、`absl`、`// Asteria:` で始まるコメントで
  Asteria の変更だと分かるようにする)。コメントと文書は日本語。
- Rust: edition 2021、MSRV 1.80、`rustfmt`、`clippy -D warnings`、`unsafe` は FFI 境界だけ(`// SAFETY:`)。
