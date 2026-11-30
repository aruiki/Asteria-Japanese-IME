# 0093. Windows との接点は Mozc に戻し、AI の文の選び直しだけを Rust から呼ぶ

- 状態: 提案
- 日付: 2026-11-30
- 関係: docs/adr/0012(Mozc ベース)、0013・0015(LM のリランク)、0039(文全体の選択の覚え)、0067(AI の初回結果を待つ)、
  0009(TSF TIP の構造)。根拠の測定は docs/verification/engine-vs-ai-20261130.md

## 背景

v5.5.0 で IME の全体(TSF の TIP・候補の窓・変換サーバー・辞書・AI)を Rust に置き換えた。そこから不具合が続いている
(v5.5.1 の TIP の登録、v5.5.2 のキー入力の受け口の登録漏れなど)。利用者(2026-11-30): バグが多すぎて行き詰まっている。
特に Mozc が引き受けていた Windows との相性の問題が表に出ている。

- Windows 側の大きさ: Mozc の TIP と候補の窓は約 27,600 行、Rust の `asteria-tip-win` と `asteria-renderer` は約 4,100 行。
  再変換、前後の文字の取得、IMM32 のアプリへの対応、入力モードの同期(IMM 側との突き合わせ)、タッチキーボード・Windows 検索との
  連携などがない。v5.2 で Mozc 側に入れた入力モードの修正も、Rust 版では作り直しになっている。
- 公開版(Latest)は Mozc 版の v5.4.0。v5.5.x はまだ公開していない。

一方で、v5.5 系で精度は上がった。測ると、伸びはエンジン(辞書・ラティス)ではなく、**AI で文を選び直す層**から来ている。

| | Mozc・AI なし | Rust・AI なし | Mozc＋AI | Rust＋AI |
| --- | ---: | ---: | ---: | ---: |
| heldout(300) | 83.0% | 82.7% | 96.0% | 98.7% |
| ajimee(200) | 52.5% | 54.5% | 93.5% | 95.5% |

ローマ字の解釈は関係しない(評価はかなで渡す)。

## 決めること(提案)

**製品は Mozc 版(v5.4.0 の系統)に戻す。Mozc の変換の中で、「読みと前の文から最良の文と区切りを決める」所だけを、
Rust のエンジン(`asteria_engine.dll`)に任せる。**

```
アプリ ── TSF ── Mozc の TIP・候補の窓(そのまま)
                      │ Mozc の IPC(そのまま)
                 mozc_server
                   ├ セッション・ローマ字・辞書・ユーザー辞書・学習(そのまま)
                   ├ ImmutableConverter → 文の候補(kotori_sentences)
                   └ LmRewriter
                        ├ 覚え(memo)・先回り・AI の状態(kPending/kReady)・時間の上限(そのまま)
                        └ 文の選び直し ──► asteria_engine.dll(Rust、同じプロセス内)
                                             asteria-lattice の文の候補 K=16
                                             ＋ Mozc から渡した文の候補
                                             ＋ asteria-lm の MultiModelScorer(genmai・TinySwallow)
                                             ＋ 文脈の学習(ContextHistory)
```

### 1. Rust 側: `asteria-engine-ffi`(新しい crate、cdylib)

C の関数だけを出す。panic は境界で `catch_unwind` で止め、失敗は「選べなかった」として返す(Mozc は今の C++ の順のまま続ける)。

| 関数 | 役目 |
| --- | --- |
| `asteria_engine_abi_version()` | 版の確認。Mozc 側の期待と違えば使わない |
| `asteria_engine_open(dir, tier, gpu)` | 辞書・モデルを読む。llama.cpp は Rust 側だけが読む |
| `asteria_engine_choose(h, reading, left, following, extra_sentences, deadline_ms, out)` | 読みと前後の文から、文の候補を点の順に返す。各候補は文節ごとの(読みの文字数, 表記) |
| `asteria_engine_learn(h, reading, chosen, rejected, left)` | 選び直した結果を文脈の学習へ渡す |
| `asteria_engine_cancel(h)` / `asteria_engine_close(h)` | 打ち切り・後始末 |

`choose` の中身は、評価で 98.7% を出した `asteria-ime-eval run` と同じ手順(`sentences(reading, 16)` → `score_and_generate` →
`ScoreWeights::combine` → `rerank_with_histories`)にする。評価と製品で手順が分かれないよう、その手順を `asteria-lm` か新しい
crate の関数 1 つにまとめ、`asteria-ime-eval` と FFI の両方から呼ぶ。

### 2. Mozc 側: `0002` のパッチの LmRewriter

- 起動時に `asteria_engine.dll` を `LoadLibrary` する(llama.cpp の DLL と同じ読み方。Bazel に Rust を入れない)。
  読めない・版が違うときは今の C++ の AI のまま動く。
- 文全体の選択(`ApplyBest` が使う覚えを作る所)で、`kotori_sentences()` の上位を `extra_sentences` として渡し、
  返ってきた最良の文の区切りで切り直す。区切り直しと候補の並べ方は今の仕組み(0039)をそのまま使う。
- **Mozc の文を必ず渡す**: Rust の辞書は Mozc のユーザー辞書を知らない。Mozc の文を候補に含めれば、ユーザー辞書の語も
  AI の採点に乗る。
- Rust のエンジンを使うときは、C++ の `ZenzScorer` でモデルを読まない(VRAM を二重に使わない)。
- 入力中の予測(`RewriteSuggestion`)・打ち間違いの補正・数字の扱いは、第 1 段では C++ のまま。移すかは別に測って決める。

### 3. 配布

- MSI は Mozc 版(`mozc-windows.yml`)。CI で `cargo build -p asteria-engine-ffi --release` を足し、DLL を同梱する。
- `Asteria-Setup.exe`(0092)と `asteria-downloads` の受け取りはそのまま使える。
- 設定画面は Mozc 版の HTML の設定画面(0084)。Rust の `asteria-config` は使わない。
- Rust の TIP・候補の窓・`asteria-server` は製品から外し、評価の基準として残す(AGENTS.md の「旧 Rust 版」の扱いに戻す)。

## 進め方と合格の基準

| 段 | やること | 合格の基準 |
| --- | --- | --- |
| 0 | v5.5.x を公開しないまま止める。直す版は v5.4.0 の系統から出す | 公開版の利用者に影響がない |
| 1 | `asteria-engine-ffi` と手順の共通化 | `asteria-ime-eval` の数値が今と同じ(heldout 296/300、ajimee 191/200) |
| 2 | Mozc のパッチで DLL を呼ぶ(既定はオフ、`ASTERIA_RUST_ENGINE=1` でオン) | `ab_suite.py` の converter_main で Rust＋AI と同等(差 1 問以内)。`--session` で Space の待ちの p95 が v5.4.0 より悪くない。`stress_test.py` で落ちない |
| 3 | 実機の確認 | 受入れ(`ImeAcceptance`)、Edge・メモ帳・Word の実入力、入力モードの切り替え(v5.2 の 3 件) |
| 4 | 既定をオンにして公開 | heldout と ajimee を PR に貼る。C++ の文全体の採点のうち使わなくなった部分を消す |

## 比べた案

- **Rust のまま TIP の穴を埋める**: Mozc の TIP の機能を 1 つずつ移す。数週間かかり、Windows の相性の問題を自分で持ち続ける。
  2026-11-30 に一度選んだが、利用者が混ぜる形に変えた。
- **Mozc の TIP と候補の窓を残し、`asteria-server` が Mozc の IPC を話す**: Mozc のセッションの決まり(出力の形・候補の窓・
  設定・再変換など)を Rust で作り直すことになる。今回の不具合と同じ種類の作業が残る。
- **Mozc の候補を Rust の採点器だけで並べ直す**(Rust のラティスを使わない): 伸びの一部が Rust のラティスの候補の
  集め方にある可能性がある。まず段 2 で「Mozc の文だけ」と「Rust の文＋Mozc の文」を比べて確かめる。

## 危うい所

- **区切りの食い違い**: Rust の文節の区切りを Mozc の区切りに当てる所(0039 の切り直し)。当てられない文は今の C++ の順に戻す。
- **2 つの辞書**: Rust の `system.dict` も Mozc の `dict-src` から作るが、版がずれると読みの確認が食い違う。同じ Mozc の
  コミットから両方を作る。
- **同じプロセスに 2 つの言語**: Rust 側の異常で `mozc_server` が落ちる。`catch_unwind`・時間の上限・`stress_test.py` で確かめる。
  落ちても TIP は Mozc のものなので、アプリ側は今までの Mozc 版と同じ振る舞いになる。
- **測った経路の違い**: 98.7% は `asteria-ime-eval` の経路。段 2 では Mozc の経路で測り直し、そちらを正とする。
