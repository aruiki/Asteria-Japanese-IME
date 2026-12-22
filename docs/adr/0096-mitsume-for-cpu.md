# 0096. GPU のない PC は mitsume で変換する

- 状態: 採用
- 日付: 2026-12-18
- 関係: docs/adr/0093(選び直しのエンジン)、0078(内蔵 GPU)、0024(GPU のない PC の軽い設定)、
  docs/verification/mitsume-20261218.md

## 背景

利用者の方針(2026-12-17): 長時間の安定化より短期の性能。最新のオープンソースの変換モデルはどんどん取り込む。

mitsume(github.com/sizumita/mitsume-engine、モデル sizumita/mitsume-v1-*、Apache-2.0)は、Mozc と SudachiDict の
辞書のラティスに小さなモデルを組み合わせた変換器で、CPU だけで速い(medium で 1 文 20〜130 ms)。

### 測ったこと(開発用のセット 9 本、1127 問。判定用のセットは報告にだけ使う)

| 変換 | GPU あり | GPU なし |
| --- | --- | --- |
| Asteria(今まで) | 1031 | 972 |
| mitsume medium だけ | — | 1007 |
| Asteria + mitsume の候補(AI が選ぶ) | 1031〜1032 | — |
| Asteria(GPU なしで mitsume medium が選ぶ) | — | **1004** |
| 同(mitsume small) | — | 977 |

- GPU があるときは、mitsume の候補を足しても、mitsume の 1 番目を残すようにしても正解はほぼ同じ(+0〜1)。今の AI の
  選び方がすでに強く、外れた問は mitsume も外すか、書き方の好み(全角・半角、送り仮名)の違いが多い。
- GPU がないときは、今の C++ の経路(CPU の zenz)より mitsume が 1 番目を選ぶ方が +32 問。外れが増えたのは
  短い文の書き方(骨粗鬆症 → 骨粗しょう症、地震 → 自信)で、増えたのは長い文。
- Space の待ち(GPU なし、日常 40 文、打ち終えて 0.15 秒): 中央値 171 → 142 ms、p95 292 → 243 ms、正解 39 → 40。

## 決めたこと

1. **GPU のない PC は、同梱の mitsume(medium)で変換する**。変換サーバーはエンジン(asteria_engine.dll)を
   GPU なしで開き、エンジンは採点器(LLM)を読まずに、mitsume の 1 番目を答えにする。2 番目から下は Mozc の文と
   mitsume の他の候補。
2. 打ち間違いの補正(AI を使わない軽い補正)、利用者の学習、候補の窓は今までどおり Asteria の仕組みで行う。
3. GPU があるときは mitsume を使わない(読み込みも計算もしない)。正解が増えず、待ちが増えるため。
4. mitsume が同梱されていない(開けない)ときは、今までどおり C++ の経路で変換する。比べるために
   `ASTERIA_MITSUME_OFF=1` で使わないようにできる。
5. 配り方: 本体の MSI は上限(1.8 GiB、docs/adr/0086)に近く、mitsume(約 580 MB)を入れるとあふれる(CAB が 2 GB を
   超えて作れなかった)。そこで追加パッケージ `AsteriaMitsume64.msi`(431 MB)に分け、`Asteria-Setup.exe` が
   **NVIDIA のドライバーがない PC だけ**受け取って入れる(docs/adr/0092 の形、高速化の MSI と同じ)。内蔵 GPU だけの PC にも
   入るが、GPU を使える PC では読み込まない。中身は `mitsume_ggml.dll`(mitsume-engine のコミット 2eb50237 から作る。
   ggml を中に持つので llama.cpp の ggml と別の DLL にしておく)と `mitsume` フォルダ(mitsume-v1-medium の版 45bda2ec)。
   取得と SHA-256 は `training/mitsume/`、作り方は `mozc/mitsume-addon/`。使用許諾は docs/licenses.md、
   NOTICE-third-party.txt、mitsume フォルダの NOTICE-mitsume.txt。
6. mitsume-engine は Windows でそのままでは作れないので、2 か所の修正を当てて作る
   (`training/mitsume/mitsume-engine-windows.patch`、上流に報告する)。ggml-cpu がレジストリを読むのに advapi32 を
   つながない。Ninja があると PATH の先頭のコンパイラを使い、CI の Windows では MinGW の g++ になって落ちた
   (2026-12-18、main の最初の CI)ので、Windows では Visual Studio の生成器(MSVC)にする。

7. 6 文字までの短い読みでは、mitsume の点に辞書のありふれ具合を足して 1 番目を選び直す(2026-12-23 追記)。手がかりが
   少ないと、mitsume は辞書にあってもまず書かない字を選ぶ(でんしゃ → 田舎)ことがあり、選ぶ役の AI がいない GPU なしの
   PC では、それがそのまま 1 番目に出ていた。長い読みは選び直さない。数と重みの選び方は
   docs/verification/cpu-short-20261223.md。

## 採らなかったこと

- GPU があるときに mitsume の候補を AI に選ばせる・mitsume の 1 番目を残す: 正解が増えない(上の表)。
- mitsume small: medium より 27 問少ない。速さは medium で足りている。
- 入力中に mitsume だけを先に回す仕組み: 変換サーバーは打っている間に先回りの変換(docs/adr/0071)をしていて、
  その中で mitsume も回るので、Space の待ちは上のとおり減った。別の仕組みは今は要らない。

## 追記(2026-12-19): GPU のある PC でも Eco で使う

利用者の方針(2026-12-18「むしろ軽量に動く限界を突き詰めた方が良い」)。GPU のメモリを大きく減らすには
TinySwallow を外すしかなく、そうすると正解が mitsume の形とほぼ同じになる(docs/verification/light-limits-20261218.md)。
そこで、設定の品質 **Eco** を「GPU を使わず mitsume の形で動かす」に変えた。

- Eco を選び、mitsume が入っていれば、変換サーバーは GPU を使わない(`LlamaForceCpu`)。C++ の側のモデルを外して
  CPU で読み直し、エンジンは GPU の方を閉じて mitsume の方を開く(閉じる処理は別のスレッドで、打鍵を止めない)。
  Standard に戻すと、GPU で読み直す。mitsume がなければ、前の Eco(小さい zenz を GPU で)のまま。
- 配り方: `AsteriaMitsume64.msi` を NVIDIA のドライバーがある PC にも入れる(5 の条件を外した)。
- 実測(RTX 3060、session の経路で打ってすぐ Space、日常・短文・ローマ字・文章の 682 問):

| 設定 | 正解 | Space の待ち 中央値 / p95 | GPU のメモリ |
| --- | ---: | --- | ---: |
| Standard | 648 | 141 / 375 ms | 約 3.9 GB |
| 前の Eco(GPU の判定が遅れて混ざった形。参考) | 609 | 133 / 438 ms | — |
| **新しい Eco(最初から)** | **636** | **78 / 281 ms** | **0 GB(増えない)** |
| 新しい Eco(Standard から途中で切り替え) | 636 | 78 / 281 ms | 切り替え後は約 0.3 GB |

converter の経路(開発用 1127 問)では、GPU を使わない mitsume の形が 1004 問、前の Eco に近い設定
(小さい zenz、候補 4、LLM なし)が 955 問・GPU のメモリ 0.36 GB。
