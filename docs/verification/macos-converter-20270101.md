# Mozc の変換サーバーを Mac で動かした結果(2027-01-01)

[ADR 0128](../adr/0128-macos.md) の段階 2。Mozc(a069a88d + 0001〜0003 + mac/0004)を通して測った。0001〜0003 は `main` の 075591f のもの。

## 条件

- Mac: Apple M6、メモリ 32 GB。Xcode 27.3 でビルドした。評価は 1 本ずつ流し、ほかに GPU を使う処理は動かしていない。
- 作業ツリーは `mozc/tools/mac/setup_mozc_tree.sh` で作った。モデルは[段階 1](macos-engine-20270101.md) と同じ。辞書は製品と同じ作り方(短文の語彙と固有名詞を含む。`--define=asteria_name_lexicon=true`)。

## 精度(`mozc/eval_baseline.py --context`、1 番目の候補)

| セット | AI なし | AI あり(Standard) |
| --- | ---: | ---: |
| ajimee(200) | 105(52.5%) | 193(96.5%) |
| idioms(25) | 22(88.0%) | 25(100%) |
| nuance(20) | 11(55.0%) | 18(90.0%) |
| daily(81) | 69(85.2%) | 81(100%) |

AI ありは `KOTORI_LM_PRELOAD=0`(読み込みを待ってから変換する)で測る。付けないと、読み込みが終わる前に全部の問を変換してしまい、AI なしの点になる。
「AI なし」は、モデルのない空のフォルダを渡した点。

外した 9 問は「作った/造った」「探究/探求」「行った/逝った」など。Windows の同じ版とは比べていない。最終評価用の heldout は流していない。

## 単体テスト

CI(`mozc-windows.yml`)の「テストする」の 54 本から Windows 専用の 11 本を除いた 43 本と、`//base:system_util_test`、`//mac` の 3 本(入力部、キーの対応、候補の窓の受け取り)の、
合わせて 47 本が通る。`//mac/...` と `package`(`Asteria.pkg`)のビルドも通る。

除いたもの: `//win32/base` の 2 本、`//win32/tip` の 8 本(`asteria_refresh_test` は Mac でも動かす)、`//renderer/win32:kotori_palette_test`。

Xcode を後から入れたときは、`bazelisk fetch --configure --force` で Bazel に調べ直させる。前の結果が残っていると、macOS 10.11 の SDK を探して失敗する。

## まだ確かめていないこと

`session_eval.py` の全問(打ち間違いを含む)、Qt の設定画面、pkg の導入、アプリでの入力、M6(32 GB)のほかの Mac。
