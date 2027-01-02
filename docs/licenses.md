# ライセンス一覧(docs/SPEC.md 16.1、REQ-16-2)

新しい依存やデータを足す PR は、この表に書き足してからマージする。依存には GPL 系を取り込まない(Asteria 自身は AGPL-3.0)。
配布物には `THIRD_PARTY_NOTICES.txt`(`just notices` で作る)を同梱する(REQ-16-1)。

## 本体

| 構成要素 | ライセンス | 備考 |
| --- | --- | --- |
| Asteria のソースコード(Mozc への変更 `mozc/patches`、`crates`、道具) | AGPL-3.0-only | Copyright (C) 2026 aruiki, stemstudio.dev。`LICENSE`。2026-12-02 から(それより前に公開した版は Apache-2.0 OR MIT のまま)。Mac 版は、全文をアプリの `Contents/Resources/LICENSE` に入れ、インストーラーの使用許諾の画面でも見せる |
| キーマップ・ローマ字表(`data/keymaps`、`data/romaji/ms-ime.tsv`) | AGPL-3.0-only | 本プロジェクトで作成 |
| Mozc のローマ字表にだけある打ち方(`data/romaji/mozc-extra.tsv`) | BSD-3-Clause(Copyright Google Inc.) | google/mozc の `data/preedit/romanji-hiragana.tsv` から、MS-IME の表と違うものだけを抜き出した。著作権の表示は Mozc と同じ |
| Mozc の元のコード | BSD-3-Clause(Google) | Asteria の変更を当てても、Mozc の部分は元のライセンスのまま |

## Windows 版の MSI(Mozc 版、現在の配布物)に同梱するもの

次の配布準備候補には短文語彙115,318語を追加する。公開v2.0.0の同梱物は変更していない。

`Asteria64.msi`(`.github/workflows/mozc-windows.yml`、docs/adr/0012、0016)。インストーラの使用許諾
(`mozc/tools/gen_assets.py` が作る `license.rtf`)と、インストール先の `NOTICE-*.txt`・`LICENSE-*.txt`・`documents`
(Mozc の `credits_en.html`。Abseil・Protocol Buffers・Qt などの全文)に同じ内容を載せる。`check_release.py` がそろっているかを確かめる。

| 構成要素 | ライセンス | 取得元・固定 | 備考 |
| --- | --- | --- | --- |
| Mozc | BSD-3-Clause(Copyright Google Inc.) | google/mozc(`MOZC_COMMIT` で固定)+ `mozc/patches/` | Google の名前を推奨の表示に使わない(第 3 項) |
| 短文の追加語彙（配布準備候補） | SudachiDict Apache-2.0、UniDic/NEologd等の全帰属。頻度由来の選択・加工TSVはCC BY-SA 4.0 | SudachiDict 20261015/commit830bf9e、zenz-v2.5-dataset Wikipedia全量/7d9c9ea。training/lexicon/package.jsonで固定 | 名詞の読み/品詞/コストをMozcへ対応し、全量頻度で選択。既存語は上書きしない。short_lexicon.tsv/jsonとNOTICE-short-lexicon.txtを同梱。原生成時のproduct_adopted=falseは生成記録として保持 |
| 新しい固有名詞の辞書(name_lexicon.tsv) | CC BY-SA(Wikipedia日本語版の執筆者) | utuhiro78/mozcdic-ut-jawiki、コミット cd3c637e で固定(`mozc/tools/stage_ut_lexicon.py` が SHA-256 を確かめる) | Mozc の辞書と短文の追加語彙にない(読み, 表記)だけを選び、品詞(固有名詞・一般)と固定のコストを付けて同梱。加工した辞書も CC BY-SA |
| 単漢字の追加分(single_kanji_extra.tsv、variant_rule.txt の後半) | Unicode License v3(Copyright 1991-2026 Unicode, Inc.) | Unicode 17.0.0 の Unihan.zip(`mozc/tools/gen_single_kanji_extra.py` が SHA-256 を確かめる) | 元の一覧にない字の読みと異体字の関係。全文は `NOTICE-third-party.txt` |
| Qt 6.9.1 | LGPL-3.0 | Mozc のビルド手順(`build_qt.py`) | 動的リンク(Qt6*.dll)。差し替えられる。差し替え方とソースの入手先は `NOTICE-third-party.txt`、LGPL-3.0 が取り込む GPL-3.0 の全文は `LICENSE-GPL-3.0.txt`(Qt のソースの `LICENSES/GPL-3.0-only.txt`) |
| Qt 6.9.1(Mac 版) | LGPL-3.0 | Mozc のビルド手順(`build_qt.py`) | 動的リンク(framework と dylib)。`qyieldcpu.h` に macOS の SDK でビルドできるようにする修正(QTBUG-145239)を加える。差し替え方(署名し直す)とソースの入手先は、Mac 用の `NOTICE-third-party.txt`(`mozc/patches/mac` の `src/data/asteria_mac`) |
| Llama-3.1-Swallow-8B-v0.5 Q4_K_M・Q3_K_M(Unreal・High の判定役) | Llama 3.1 Community License・Gemma Terms of Use(tokyotech-llm。「Built with Llama」) | Hugging Face の aruiki/Llama-3.1-Swallow-8B-v0.5-GGUF@a6258e14(元の規約の文面を同じ場所に置いた。版と SHA-256 を `rewriter/asteria_model_catalog.cc` で固定) | MSI に同梱しない。設定画面から利用者が受け取る(docs/adr/0086、カード 90) |
| Qwen3-4B・Qwen3-8B(試して採らなかった追加の AI) | Apache-2.0(Qwen) | 表に載せない | 配らない |
| Microsoft Edge WebView2 SDK 1.0.3179.45 | BSD-3-Clause 相当(Copyright Microsoft Corporation) | NuGet `Microsoft.Web.WebView2`(Mozc パッチの `MODULE.bazel` で SHA-256 固定) | `WebView2LoaderStatic.lib` を `mozc_tool.exe` に静的リンク(HTML の設定画面、docs/adr/0084)。WebView2 の実行環境は同梱しない。全文は `NOTICE-third-party.txt` |
| llama.cpp / ggml | MIT | Windowsビルドb11259(Vulkan、固定SHA)。ggml-base.dllだけ同じ固定ソースにメモリ確保失敗の修正を加えてBazelで再構築 | 実行時に読み込むDLL。変更はMozcパッチ内`src/bazel/llama_oom.patch`。`ggml-rpc.dll`は入れない(REQ-15-1、作業カード41)。`ggml-cpu-sapphirerapids.dll`も入れない(モデルを片付けるたびに落ちるため、docs/adr/0123) |
| llama.cpp / ggml(Mac 版) | MIT | `third_party/llama.cpp`(b11259)を `mozc/tools/mac/build_llama.sh` で作る(Metal と CPU) | 実行時に読み込む dylib。変更は `llama_oom.patch` と `mozc/tools/mac/llama_metal_exit.patch`。全文は `LICENSE-llama.cpp.txt` |
| Rust のライブラリ(Mac 版のエンジン) | MIT、Apache-2.0、Unicode-3.0、ISC、Unlicense、Zlib | `Cargo.lock` | `asteria_engine.dylib` に静的リンク。一覧と全文は、エンジンを作るときに `mozc/tools/mac/make_rust_licenses.py` が `LICENSE-rust-crates.txt` にまとめる(全文がないものがあれば止まる) |
| LLVM OpenMP ランタイム(`libomp.dll`) | Apache-2.0 WITH LLVM-exception | llama.cpp の公式 Windows ビルドに含まれる | 全文は `LICENSE-llvm-openmp.txt`(llvm-project llvmorg-20.1.0 の `openmp/LICENSE.TXT`) |
| zenz-v2.5-small | CC BY-SA 4.0(Keita Miwa。元は ku-nlp/gpt2-small-japanese-char) | `training/zenz/fetch.sh`(版と SHA-256 を固定) | q8_0 に量子化して同梱。`NOTICE-zenz.txt` |
| genmai-310M | CC BY-SA 4.0(subdiox。zenz-v2.5-medium © Keita Miwa の追加学習。元は ku-nlp/gpt2-medium-japanese-char) | `training/genmai/fetch.sh`(版 143e574c と SHA-256 を固定)、`training/genmai/convert.py` | q8_0 に量子化して同梱。変換の中心(docs/adr/0085)。`NOTICE-zenz.txt` |
| zenz-v2.5-native-generator-20261017 | CC BY-SA 4.0 | zenz-v2.5-smallを追加学習。training/contrastive/native_generator.jsonでSHAを固定 | Q8_0、追加候補生成専用。NOTICE-zenz.txtに元モデル・変更点を表示 |
| mitsume-v1-medium・mitsume-engine | Apache-2.0(sizumita)。`lexicon.dict` は Mozc(BSD-3-Clause)と SudachiDict(Apache-2.0)から作られたもの。DLL は ggml(MIT)を含む | `training/mitsume/fetch.sh`(版 45bda2ec と SHA-256 を固定)、`training/mitsume/build_dll.sh`(コミット 2eb50237 を固定。Windows で advapi32 をつなぐ修正を当てる) | GPU のない PC の変換(docs/adr/0096)。追加パッケージ `AsteriaMitsume64.msi`(どの PC にも入る。GPU のある PC では設定の Eco で使う)に `mitsume_ggml.dll` と `mitsume` フォルダ(元の LICENSE・README と NOTICE-mitsume.txt)を入れる。`NOTICE-third-party.txt` |
| mitsume-v1-medium の `english.dat`(Mac 版) | Apache-2.0(sizumita) | `mozc/tools/mac/build_models.sh`(版と SHA-256 は `training/mitsume/` と同じ) | 変換には使わず、英単語の出やすさの表だけを変えずに同梱する(docs/adr/0128)。元の LICENSE と `NOTICE-mitsume.txt` を同じフォルダに入れる |
| TinySwallow-1.5B | Apache-2.0(Sakana AI) | `training/llm/make.sh`(版を固定) | Q5_K_M に量子化して同梱。`NOTICE-tinyswallow.txt` |
| カタカナ語英字辞典 / Asteriaカタカナ英語辞書 | CC-BY-SA-3.0 | KEINOS/google-ime-user-dictionary-ja-en、7d241dafcf6ee1f9eafefc0ae7a929c095860246。Mozc MODULE.bazelで各ファイルのSHA-256を固定 | カタカナ語英字辞典コミュニティ・KEINOS・EDICT/EDRDGへ帰属。正規化・読み検査・説明部分除去・重複除去・表記補完・最大4表記へ加工。MSIにAsteriaEnglish.tsv、AsteriaEnglish-source.json、NOTICE-katakana-english.txtを同梱。加工後もCC-BY-SA-3.0 |
| Microsoft Visual C++ ランタイム | Visual Studio のライセンス | MSVC | 再配布が認められたもの |
| 初期変換の追加連語 | CC BY-SA 4.0(Wikipedia日本語版の執筆者、Keita Miwa) | zenz-v2.5-datasetのWikipedia学習区間01〜07。training/collocations/sources.jsonでrevision/範囲/SHAを固定 | 短い連語へ加工。Common Crawl/dev区間・評価参照表記は使用しない。元のMozc40件はBSD-3-Clause。fast_collocations.txt/jsonとNOTICE-fast-collocations.txtを同梱 |
| 用例由来の追加連語 | BSD-2-Clause(Hiroyuki Komatsu、Shoji Ogura、Tsuyoshi Horo) | Japanese Usage Dictionary 2025-01-25。usage_dict.txtとLICENSE、Mozc cforms.defのSHAをsources.jsonで固定 | 引用用例だけから短い連語を抽出し、末尾を既存活用規則で展開。全文ライセンス・出典・変更はNOTICE-fast-collocations.txt |

## 旧 Rust 版(`asteria-server`、TSF TIP)の配布物に同梱するもの

| 構成要素 | ライセンス | 取得元・固定 | 備考 |
| --- | --- | --- | --- |
| Rust のクレート | MIT、Apache-2.0、Unlicense、Zlib、Unicode-3.0、ISC(`libloading`、`suiko-sudachi` 経由) | `Cargo.lock` | 認めるライセンスは `about.toml`。CI の `licenses` ジョブで、ほかのライセンスが入ったら落とす |
| llama.cpp / ggml | MIT | `third_party/llama.cpp`(サブモジュール、コミット固定) | asteria-server に静的リンクする |
| システム辞書(Mozc dictionary_oss 由来) | IPAdic(NAIST)のライセンス、ICOT Free Software の条件、沖縄辞書(Public Domain) | `data/dict-src/fetch.sh`(google/mozc のコミット固定、SHA-256 で検証) | 条文は取得した `README.txt`。辞書を配布するときは全文を同梱する |
| Mozc | BSD-3-Clause | 同上(`LICENSE`) | 辞書ソースの取得元のライセンスとして同梱する |
| VC ランタイム | Visual Studio のライセンス | MSVC(`/MT` で静的リンク) | 静的リンクの再配布は認められている |

## 製品のコードに数値だけを使う研究(データは取得も同梱もしない)

| 出典 | 使った数値 | 条件・扱い |
| --- | --- | --- |
| Dhakal, Feit, Kristensson, Oulasvirta. Observations on Typing from 136 Million Keystrokes. CHI 2018(doi:10.1145/3173574.3174220)の表 1 | 1 文字あたりの打ち違い 1.65%、抜け 0.80%、余分 0.67% | 打ち間違いの起こりやすさ(`rewriter/asteria_typo_model.cc`、docs/adr/0076)。論文の数値(事実)だけを使う。打鍵のデータ(研究・非営利の利用に限る)は取得も同梱もしない |
| Grudin. Error Patterns in Novice and Skilled Transcription Typing. Cooper 編 Cognitive Aspects of Skilled Typewriting(Springer, 1983)6 章の表 6.1 と本文 | 入れ替えの割合(熟練者の平均 7.2%)、打ち違いの相手(同じ段の隣 31%、同じ指の上下 16%)、余分なキーの大半が隣のキー | 同上。本文の記述から置いた仮定(余分なキーの 8 割)と、データのないかなの段の誤り(ず/づ、拗音の抜け)の率(0.5%)は ADR0076 に明記 |

## 同梱しないもの

| 構成要素 | ライセンス | 扱い |
| --- | --- | --- |
| zenz-v2.5 のモデル(旧 Rust 版) | CC BY-SA 4.0 | 旧 Rust 版の配布物には入れない。利用者が `just zenz` で取得・変換する(docs/adr/0007、0008)。Windows 版の MSI には同梱する(上の表) |
| AJIMEE-Bench(評価セット) | CC BY-SA 3.0 | 評価にだけ使う。`eval/fetch.sh` で取得し、コミットも配布もしない |
| ビルドにだけ使うクレート(prost-build、protox、cc、cmake など) | MIT、Apache-2.0 など | 配布物に入らないので `THIRD_PARTY_NOTICES` から除く(`about.toml`) |
