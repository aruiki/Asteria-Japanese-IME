# ローマ字のキーの評価セットと基準値(2026-11-30、ADR 0093 の段 2b)

かなの評価では、打ったキーの情報(打ち間違い・英単語・書き方の揺れ)が見えない。段 2c(打ったキーを観測、読みを仮説にする)を
測るために、同じ問題をローマ字のキーにしたセットを作り、今の Rust のエンジン(`asteria-engine` の `Engine::choose`)の基準値を測った。

## セット

`eval/sets/make_romaji_sets.py`(種 20261130)。`romaji` に打ったキー、`input` に意図した読み、正解は元のまま。

| セット | 問数 | 元 | 中身 |
| --- | ---: | --- | --- |
| clean-dev / clean-judge | 241 / 420 | dev: daily・short-dev・homophone、judge: heldout・short-heldout | 打ち間違いなし。ヘボン式と訓令式を問題ごとに混ぜる |
| typo-dev / typo-judge | 241 / 420 | 同上 | 1 問に 1 か所だけ打ち間違える(下) |
| english / english-conflicts | 20 / 24 | 既存(2026-10-28) | 英単語をローマ字のキーで打つ |

- 打ち間違いの作り方は**変換器と無関係**: QWERTY の隣のキーへの置き換え 0.4・抜け 0.3・隣のキーの挿入 0.15・前後の入れ替え 0.15
  (重みは仮の値で、変換の結果を見て決めていない)。打った読みが意図した読みと同じになる間違い(`tsu` → `tu` など)は選び直す。
- 確かめ: `asteria-ime-eval` の `reading_differs`(Composer で読みにしたものが意図した読みと違う問題の数)が clean で 0、
  typo で全問。記号は Mozc の既定(全角の ？！、。)に合わせる。
- judge は**調整に使わない**(heldout と同じ扱い)。

## 基準値(今の Rust のエンジン、Standard、RTX 3060)

`asteria-ime-eval run`(`--bundle "C:/Program Files/Asteria" --runtime-dir "C:/Program Files/Asteria" --tier standard`、AI なしは
`--bundle` なし)、辞書は導入済みの `data/system.dict`。

| セット | 問数 | AI なし Acc@1 | AI なし Acc@10 | AI あり Acc@1 | AI あり Acc@10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| clean-dev | 241 | 83.8% | 99.6% | 99.6% | 99.6% |
| typo-dev | 241 | 0.0% | 0.0% | 0.0% | 0.0% |
| clean-judge | 420 | 83.8% | 96.7% | 98.6% | 99.5% |
| typo-judge | 420 | 0.0% | 0.2% | 0.7% | 0.7% |
| english | 20 | 0.0% | 0.0% | 0.0% | 0.0% |
| english-conflicts | 24 | 75.0% | 91.7% | 83.3% | 91.7% |
| (参考)かなの heldout | 300 | 82.7% | 96.0% | 98.7% | 100.0% |

AI の採点の失敗は 0 件(全セット)。

## 読み取れること

- **書き方の揺れは問題にならない**: clean-judge は AI ありで 98.6%(かなの heldout 98.7% と同じ水準)。ヘボン式と訓令式を混ぜても、
  読みが同じなら結果は同じ。
- **打ち間違いは今のエンジンではほとんど直らない**: typo は AI ありでも 0.0%・0.7%。今の `Engine::choose` は打ったキーの読みを
  正しいものとして扱い、その読みの中で文を選ぶ。たとえば「お疲れ様です」を `otukaresmaadesu` と打つと「お疲れ様でさう」になる。
  正しい読みが候補に入らないので、AI の採点では取り戻せない。かなの評価では、この弱点が見えていなかった。
- **英単語はキーのままでは出ない**: english は 0%(`github` → 「ぎてゅb」)。`Engine::choose` は英単語の表記
  (`RomajiEnglishLookup`)をまだ候補に入れていない。english-conflicts(英字に見える日本語)は AI ありで 83.3%。
- 段 2c の伸びしろは typo の 661 問と english の 20 問。打ったキーから読みの候補を複数作り(打ち間違いの補正と英単語)、
  `log P(キー|読み) + 文の点` でまとめて選べば、ここを取りにいける。clean で悪くならないことが条件。
- 打ち間違いの重みは仮の値。実際の打ち間違いの分布(同意を得た誤変換の報告のキー)が集まったら、判定用を作り直す。

## Mozc 版(v5.4.0)との比べ

`ab_suite.py --session`(製品と同じ session の経路でキーを打つ)、変換器は #263 の木をローカルでビルドしたもの
(`D:/dev/bins/v540`)、モデルは v5.4.0 と同じ組(genmai・zenz-small・TinySwallow、Vulkan)。結果は `D:/dev/ab/romaji-v540/`。

| セット | Mozc v5.4.0(AI あり) | Rust のエンジン(AI あり) |
| --- | ---: | ---: |
| clean-judge | 408/420(97.1%) | 414/420(98.6%) |
| typo-judge | **261/420(62.1%)** | 3/420(0.7%) |
| english | 0/20 | 0/20 |

Space → 候補の AI の時間(Mozc): 中央値 16 ms、p95 485 ms(860 回)。

- **打ち間違いは Mozc 版が大きく勝つ**。Mozc 版には打ったキーの近さで読みを直す補正(`kotori_typo_model`)がある。
  Rust のエンジンにはまだない。段 2(Mozc から DLL を呼ぶ)で、Mozc の補正した文を外の候補(`extra`)として渡さないと、
  typo で 62% → 1% に落ちる。段 2 の合格の基準に「typo-judge で Mozc 版より悪くならない」を足す。
- 打ち間違いなしは Rust のエンジンが少し上(+6 問)。英単語は両方 0(この 20 問は、どちらでもキーのままでは出ない)。

## 次

- 段 2c の合格: clean で悪くなる問 0、typo と english で正解が増える、Space の待ちの p95 が段 2 より悪くない。
