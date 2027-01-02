# Mozc へのパッチの索引

google/mozc(`.github/workflows/mozc-windows.yml` の `MOZC_COMMIT`)に 0001 → 0002 → 0003 の順に当てる。
作り直しは `mozc/tools/make_patches.sh`(0001 はそのまま、0002・0003 を作業ツリーから作る)。
Mozc や llama.cpp を上げるときは、この表で「何を守る変更か」と関係する ADR を確かめる
(docs/IMPROVEMENT_PROPOSALS.md の案 13)。

## 0001-kotori-branding(名前と識別子。docs/adr/0012 の段階 2、作業カード 21)

| ファイル | 目的 |
| --- | --- |
| `base/const.h` | 製品名・会社名、イベント・ミューテックス・パイプの接頭辞、ウィンドウクラス、レジストリのキー |
| `win32/base/tsf_profile.cc` | テキストサービスの CLSID とプロファイルの GUID(本家の Mozc と並べて入れられるように) |
| `base/system_util.cc` | インストール先を調べるときに読む登録の CLSID を Kotori のものにする(本家の Mozc の CLSID のままだと、Mozc や Mozkey が入っている PC で相手のフォルダのサーバーを起動して動かなかった。issue #297) |
| `win32/installer/*` | MSI の製品名・製造元・UpgradeCode・インストール先 |
| `win32/tip/*`、`build_tools/mozc_win32_resource_template.rc`、`gui/base/util.cc` | 言語の一覧・ウィンドウ・GUI に出る名前 |

## 0002-kotori-lm-rerank(AI の変換・予測・設定画面)

| ファイル | 目的 | ADR |
| --- | --- | --- |
| `MODULE.bazel`、`bazel/BUILD.llama_cpp.bazel` | llama.cpp のヘッダーと、Windows の公式ビルド(DLL、SHA-256 固定)の取得 | 0013、0016 |
| `base/asteria_environment.*`(と試験)、`server/mozc_server.cc` | 開発と評価のための環境変数を、製品の変換サーバーでは効かなくする(一覧は `mozc/README.md`) | — |
| `rewriter/llama_runtime.*` | llama.cpp の DLL を実行時に読む。AI を載せる GPU を選ぶ(専用 GPU、VRAM 3 GiB 以上。設定がオンなら内蔵 GPU) | 0016、0024、0078 |
| `engine/engine_converter.*` | AI の結果を待って候補を出す、ライブ変換(入力中の AI の変換を未確定の文字に出し、Enter で表示どおりに確定)、入力中に候補の窓を出さない設定(候補は作り、出力とキーの扱いだけ変える。`session/session.*` の `KotoriShowsSuggestion`) | 0067、0077、0081 |
| `rewriter/kotori_homophone_hint_rewriter.*` | 同音語のヒント(見分ける手がかりの語を候補の説明に出す) | 0079 |
| `rewriter/kotori_romaji_english.*`、`rewriter/lm_rewriter.*` の `FindEnglishWord` | 英語の名前をローマ字のまま打てる(github → GitHub。文脈で 1 番目を決める) | 0080 |
| `gui/tool/kotori_support_reminder.*` | 応援のお願いの通知(3日ごと)。一度も通知を出していないアプリで Windows が設定を「見つからない」と返しても出す。出せなかったら1時間後に出し直し、結果を support-reminder.ini に残す。AppContainer・パッケージのアプリから起動されたらすぐ終わる | — |
| `config/character_form_manager.cc`(と試験) | 英字は、まだ選んでいなければ半角で出す(数字・記号は全角のまま) | 0082 |
| `rewriter/kotori_context_history.*`、`rewriter/lm_rewriter.*` の `Finish`・`CheckResizeSegmentsRequest` | 同じ文で確定した文を文節ごと覚え、同じ文には AI を通さずにその文を出す(同じ間違いを二度しない)。記録は `asteria_context.db` に暗号化して置き、前の `asteria_context.tsv` は移して消す | 0075、0082 |
| `win32/tip/asteria_input_scope.*`(と試験)、`win32/tip/tip_private_context.*`、`protocol/commands.proto` の `ASTERIA_NO_LEARNING`、`request/conversion_request.h`、`session/session.cc`、`engine/engine_converter.cc`、`rewriter/lm_rewriter.*` の `UsesLearnedContext` | アプリが「記録しないでほしい」と伝える欄(プライベート ウィンドウ)では、覚えたものを使って変換だけし、新しく覚えない。欄を離れると、確定した文字を前の文にも取り消しにも使わない。暗証番号の欄は、パスワードの欄と同じに扱う。Mac のセキュア入力中も同じ欄の種類を使う | 0128 |
| `rewriter/user_boundary_history_rewriter.*`(と試験) | AI がオンのときは、覚えた区切りで AI の選んだ文を切り直さない(古い学習で 1 回目だけ外れた) | カード 89 |
| `gui/config_dialog/*`(`KotoriPolishSettings`)、`gui/config_dialog/character_form_editor.cc` | 設定画面の左の一覧・検索・カードの見た目・わかりやすい言葉と説明 | 0083 |
| `rewriter/zenz_scorer.*` | zenz / LLM の採点(前置きの使い回し、候補の木)、ビームサーチ(複数の根をまとめる)、計算量の累計 | 0013、0016、0024 |
| `rewriter/lm_rewriter.*` | 文全体の選択(生成 + 採点)、文節ごとの並べ替え、入力中の予測と Tab、先回りの変換、時間の上限、モデルの裏での読み込み、AI の状態、生成した文の文節分け、ユーザー辞書の保護 | 0015〜0027 |
| `rewriter/lm_rewriter_test.cc` | 生成した文の文節分けのテスト(`bazelisk test //rewriter:lm_rewriter_test`) | 0027 |
| `engine/engine_converter.*` の `AsteriaShowsPastInputs`、`engine/engine_output.cc`、`converter/candidate.h` の `asteria_past_input` | 設定をオンにすると、打っている途中に、前に入力した文を変換の結果の上に出す | 0131 |
| `rewriter/variants_rewriter.cc` の `IsWordWithLetters`、`rewriter/asteria_katakana_english.cc` の `IsBrokenLoanword` | 一覧に、全角の英字の重複と、外来語を漢字に区切り間違えた候補を並べない(#528) | |
| `rewriter/rewriter.cc`、`rewriter/BUILD.bazel` | `LmRewriter` を書き換えの列に加える | 0013 |
| `converter/immutable_converter.cc`、`converter/segments.*` | 区切りの違う文全体の候補(`kotori_sentences`)をラティスから出す | 0015 |
| `protocol/config.proto` | 設定(AI 変換、品質、AI モデル、LLM のファイル、入力中の予測) | 0016、0022 |
| `gui/config_dialog/*`、`gui/base/util.cc`、`gui/tool/BUILD.bazel` | 設定画面の「AI 変換」タブ、Fluent 風のスタイル、明るい配色の固定、AI の状態 | 0017、0022、0024、0026 |
| `data/images/win/*`、`win32/base/display_name_resource.h`、`win32/tip/tip_resource.rc` | アイコンと表示名（C案の折り紙、設定、辞書） | 0018、0019、0043 |

## 0003-kotori-bundle-model(インストーラと同梱物)

| ファイル | 目的 | ADR |
| --- | --- | --- |
| `data/kotori/*` | 同梱するモデル(zenz-v2.5-small・medium、TinySwallow-1.5B。ファイルはビルドの前に置く)、NOTICE、使用許諾、インストーラの画像 | 0016、0017、0024、0043 |
| `win32/installer/*` | モデル・llama.cpp の DLL・ショートカットを MSI に入れる | 0016、0017、0018 |

## mac/0004-asteria-macos(Mac 版だけ。docs/adr/0128、作業カード 111)

0001〜0003 の後に当てる。Windows のビルドは `mozc/patches/*.patch` だけを当てるので、ここの変更は Windows 版に入らない。
作り直しは `mozc/tools/mac/make_patch.sh`。0001〜0003 を変えて当たらなくなったら、CI の「Mac patches」が落ちる。

0002 と同じファイルを変えると当たらなくなりやすいので、できるだけ Mac だけのファイルに書き、共通のファイルでは、もとの行を書き換えずに足す。

Mac だけのファイル:

| ファイル | 目的 |
| --- | --- |
| `mac/mozc_imk_input_controller.*` | AI の答えを待って取り直す。確定を待つ間のキーの順番を守る。セキュア入力の間は学習しない。前の文を最大 256 文字読む |
| `mac/KeyCodeMap.*` | Control+Shift+文字を小文字にそろえ、Control+Shift+R(再変換)を効かせる |
| `mac/asteria_text_area.*` | 変換中の文字が何行目まであるかをアプリに聞く(候補の窓を重ねないため) |
| `mac/asteria_mistake_mark.*`、`mac/asteria_mark_window.*` | 言葉の間違いの点線。場所をアプリに聞き、透明なウィンドウで重ねて描く |
| `mac/asteria_multi_type.*` | MultiType の入力部の側。ターミナル・エディター・そのほかのアプリを見分け、かな・英数キーに合わせる |
| `mac/asteria_proofread.*` | 書き終えた文章の校正。選んだ文章を、アプリの入力欄で 1 文ずつ(ページでは全体を 1 つで)開く |
| `gui/asteria_mac/*` | SwiftUI の設定画面(`settings_ui/`)と、その読み書き。Mac の GPU・AI の状態・メモリ。Qt の窓の見た目 |
| `renderer/mac/*` | 候補の窓と用例の窓を macOS の見た目にし、変換中の文字に重ならない所に置く。「思考中...」の行は選べない。校正の結果を短く知らせる(`asteria_notice`) |
| `data/images/mac/*` | 入力メニューの 1 色のアイコンと、それを描くスクリプト |
| `base/mac/mac_util.mm`、`*/Info.plist`、`build_tools/tweak_info_plist*.py` | 名前と ID |
| `mac/BUILD.bazel`、`mac/*.py`、`mac/installer/*`、`mac/Uninstaller/*`、`mac/ActivatePane/*`、`data/asteria_mac/*` | pkg と同梱物。AI のモデルは別の部品にし、アプリだけの更新用の pkg も作る。入れ替えと削除のときに、launchd の古い登録を外す。変換サーバーと候補の窓は、アプリと同じ優先度(`ProcessType`)で動かす |

Windows と共通のファイル:

| ファイル | 目的 |
| --- | --- |
| `rewriter/llama_runtime.cc`、`rewriter/asteria_engine_client.*`、`bazel/BUILD.llama_cpp.bazel` | llama.cpp とエンジンの dylib を実行時に読む。関数を引く行を変えずに済むよう、Mac で `HMODULE` と `GetProcAddress` を用意する |
| `rewriter/kotori_model_identity.cc`、`rewriter/lm_rewriter.cc` | モデルのファイルの見分け方、モデルを置く場所、dylib の名前(`asteria_engine_client.h`) |
| `session/session.cc` | 変換を待つ間に来た英数・かなのキー(Mac では命令で届く)を、押した順に効かせる |
| `engine/engine_converter.cc` | セキュア入力の間(0002 の `ASTERIA_NO_LEARNING`)は、MultiType を働かせない |
| `client/client.cc` | 通信に失敗したときのキーの記録を、Mac では書かない |
| `gui/config_dialog/*`、`gui/base/*` | `gui/asteria_mac` を呼ぶ。Mac では明るい配色に固定しない |
| `gui/about_dialog/*`、`gui/dictionary_tool/*` | 暗い配色でも読めるようにする |
| `MODULE.bazel`、`bazel/BUILD.qt.bazel`、`build_tools/build_qt.py` | SwiftUI と、Qt の macOS のスタイルの部品を使う |
| `renderer/BUILD.bazel` | 上の候補の窓の部品と試験 |
| `session/BUILD.bazel`、`engine/BUILD.bazel` | 校正の試験(`//mac:asteria_proofread_test`)から、本物の変換を使えるようにする(`visibility` だけ) |
| `rewriter/BUILD.bazel` | 英単語の表(`KotoriEnglish.tsv`)を pkg に入れられるようにする |
| `base/const.h`、`base/system_util.cc`、`config.bzl` | 名前・ID・保存先 |
| `build_defs.bzl`、`bazel/qt.bzl` | Mac のアプリを作るマクロで、`MozcConverter` などの名前を `AsteriaConverter` に替える(`server`・`renderer`・`gui/tool` の BUILD を変えないため) |
| `win32/tip/BUILD.bazel` | `asteria_refresh` を Mac の入力部からも使えるようにする |
