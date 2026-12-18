# GPU 向けの新しい変換モデルの下調べ(2026-12-18)

利用者の方針(2026-12-17「最新のオープンソースの変換モデルはどんどん取り込む」)で、GPU のある PC の変換の中心
(genmai-310M)を置き換えたり補ったりできるモデルを探した。この PC(RTX 3060)。

## 見つけたもの(2026-11〜12 に公開)

| モデル | 取得元(版) | SHA-256 | 大きさ | ライセンス | 結論 |
| --- | --- | --- | --- | --- | --- |
| nagamochi-v1-stage2(RWKV-7) | Miwa-Keita/nagamochi-v1-stage2-gguf@f8c94fb3、`model-Q5_K_M.gguf` | bac5d6a0… | 99.7M、79 MB | 重み Apache-2.0、字の表 CC BY-SA 4.0 | 単体では genmai に届かない(下) |
| zenz-v3.2-small | Miwa-Keita/zenz-v3.2-small-gguf@ef3e66e3、`ggml-model-Q5_K_M.gguf` | 29c223d4… | 95M | CC BY-SA 4.0 | 公式の llama.cpp(b11259)で読めない(字の分け方 `gpt2-small-japanese-char` が未対応)。11/03 と同じ |
| zenz-v3.5-xsmall | Miwa-Keita/zenz-v3.5-xsmall-gguf@3f1dd14a、`ggml-model-Q8_0.gguf` | 47267b11… | 31M | — | 公式の llama.cpp で読めない(独自の形 `zenz-hc4`)。小さく、GPU 向けの中心にはならない |
| VimeML ja v6(20M・200M) | Voltline/vimeml-ja-v6 | — | — | GPL-3.0 | 独自の PyTorch・Core ML の形で llama.cpp で動かない。GPL のため同梱しにくい。試していない |

## nagamochi と genmai の単体の比較(開発用 1127 問、1 番目だけ)

公式の llama.cpp(b11259、CUDA)の `llama-server` で、文脈つきのプロンプト(`\uEE02文脈\uEE00読み\uEE01`)を貪欲に
生成した。全角・半角は揃えて比べた。製品の経路(辞書・選び直し・LLM の採点)は通していない。

| セット | genmai-310M | nagamochi-v1 |
| --- | ---: | ---: |
| choice-dev(300) | **225** | 204 |
| passage-dev(240) | **208** | 197 |
| short-dev(120) | **119** | 117 |
| romaji-clean-dev(241) | **238** | 230 |
| daily(81) | **80** | 78 |
| homophone(40) | **39** | 35 |
| nuance(20) | **16** | 14 |
| idioms(25) | **25** | 22 |
| notation(60) | **58** | 56 |
| 計 | **1008** | 953 |

- nagamochi だけが当てた問は 28、genmai だけが当てた問は 83。nagamochi だけの例: ニッポン郵政公社 → 日本郵政公社、
  朝は洗浄 → 戦場、火事の日 → 家事の日。
- 製品の GPU の経路は 1031(v5.11.0 と同じ)。
- nagamochi の売りは過去の確定と訂正を手がかりにすること(開発記事、2026-12-06)で、このセットでは測れない。
  記事にも精度の数字はない。

## 製品の経路に入れるには

- 置き場の genmai を nagamochi に差し替えて `ab_suite.py` を流すと、文脈の選択が 238 → 128 に落ちた
  (「派が痛いので」「この薬ハイに優しい」)。エンジンの採点(`crates/asteria-lm/src/score.rs`)は、候補を木の形に
  まとめて KV キャッシュを途中で切り詰める作りで、RWKV のように前から状態を持ち越すモデルでは点が正しく出ない。
- `KOTORI_ZENZ_MODEL` だけを替えても、GPU ではエンジンが置き場の genmai を名指しで読むので結果は変わらない
  (1 問も変わらなかった)。

## 結論

- 今は取り込まない。単体で genmai より 55 問少なく、入れるには採点と生成を RWKV 用に作り直す必要がある。
- 次に見る: nagamochi の履歴の使い方(訂正を覚えて次の変換に効かせる)が Asteria の学習より強いか。zenz-v3.x の
  大きいもの(small より上)が出たら、llama.cpp の字の分け方の対応とあわせて試す。

結果のファイル: `D:\Asteria\builds\gpu-models\`(`greedy\genmai.json`・`naga.json`、`dev1`・`dev2`)。

## 新しいモデルを「投票役」にしたら取り返せるか(開発用 1127 問)

製品の GPU の経路が外す問の大半(96 問のうち 88 問)は、正解が候補に入っているのに選べていない。そこで、
製品の 1 番目のほかに候補の文を作り(文節を 1 つだけ別の候補に替えた文と、genmai・nagamochi の 1 番目。1 問に約 27 個)、
genmai・TinySwallow・nagamochi の 3 つで点を付けて、製品の 1 番目を覆せるかを測った。点は実験用の道具
(`crates/asteria-lm` の例、コミットしていない)で出した。nagamochi は候補を 1 つずつ採点した。

- 数え方は全角・半角を揃えたので、製品の正解は 1036(外れ 91)。外れ 91 のうち 73 は作った候補に正解がある。
- 重みと差の閾値は、問題を 2 つに分けて片方で決め、もう片方で数えた。

| 点の合わせ方 | 正解 | 直った | 外れた |
| --- | ---: | ---: | ---: |
| 製品のまま | 1036 | — | — |
| TinySwallow だけ | 1037 | 1 | 0 |
| nagamochi だけ | 1036 | 1 | 1 |
| genmai + TinySwallow + nagamochi の重み付き | 1030 | 2 | 8 |
| 3 つ全部が製品の 1 番目より高いときだけ替える(調整なし) | **1040** | 4 | 0 |

- 正解を製品の 1 番目より上に置いたのは、73 問のうち genmai 17、TinySwallow 14、nagamochi 28。ただし外れの方も上に
  置くので、合わせると打ち消し合う。
- 取り返せるのは多くて 4 問。残りは 3 つのモデルがそろって外れを選んでいて、意味や世間の知識が要る問(同音語の選び分け)。
  変換用の小さなモデルを足しても届かない。

### 結論(投票役)

- 新しい変換モデルを投票役に足しても伸びは小さい(+4 問、0.4%)。nagamochi を入れるための作り直しには見合わない。
- 伸ばすなら、選ぶ側に意味の分かる強い AI を使うか、Asteria の間違え方で選ぶ AI を追加学習する方が先。

結果のファイル: `D:\Asteria\builds\gpu-models\vote\`(候補 `cands.jsonl`、点 `genmai`・`tiny`・`naga2`・`naga3.jsonl`)。

## 選ぶ役の AI を新しくしたら取り返せるか(開発用 1127 問、同じ候補)

上と同じ候補(`cands.jsonl`)に、日本語の LLM で点を付けた(文脈つきの対数確率、実験用の道具の `llm` の型)。
どれも Q4_K_M。

| モデル | 取得元(版) | SHA-256 | 公開 |
| --- | --- | --- | --- |
| Qwen3-Swallow-8B-CPT-v0.2 | tatsuyaaaaaaa/Qwen3-Swallow-8B-CPT-v0.2-gguf@b7783aa6(Apache-2.0) | 9fc84340… | 2026-02 |
| llm-jp-4.1-8b-thinking | llm-jp/llm-jp-4.1-8b-thinking-gguf@7e48aef0(Apache-2.0) | 9ff25cfc… | 2026-09 |
| Llama-3.1-Swallow-8B-v0.5(High・Unreal の判定役と同じモデル) | aruiki/Llama-3.1-Swallow-8B-v0.5-GGUF@a96b0217 | 292a4e26… | — |

| 点の合わせ方 | TinySwallow(今) | Qwen3-Swallow-8B | llm-jp-4.1-8b | Llama-3.1-Swallow-8B |
| --- | ---: | ---: | ---: | ---: |
| その AI だけで候補から選ぶ | 941 | 948 | 955 | 975 |
| 同(取り返せる 73 問のうち) | 8 | 16 | 20 | 22 |
| 製品の 1 番目を覆す(重みと閾値を半分で決めて残りで数える) | 1037(+1/-0) | 1036(+1/-1) | 1035(+0/-1) | 1036(+2/-2) |
| genmai と合わせて覆す(同) | 1030(+2/-8) | 1032(+1/-5) | 1030(+2/-8) | 1039(+12/-9) |
| genmai とその AI の両方が別の候補を推すときだけ替える(調整なし) | — | — | — | **1044(+8/-0)** |

製品の 1 番目は 1036。SwaFlow(tokyotech-llm、2026-11)は独自の形で llama.cpp で動かず、Qwen4-35B-A3B は
この PC の GPU に載らないので試していない。

### 結論(選ぶ役)

- 新しい 2 つ(Qwen3-Swallow-8B・llm-jp-4.1-8b)は、すでに High・Unreal で判定役にしている Llama-3.1-Swallow-8B に
  届かない。取り替える理由がない。
- 一番よいのは今の判定役の Llama-3.1-Swallow-8B で、genmai と両方が推すときだけ替える形で +8・壊れ 0。製品の
  High・Unreal はすでにこのモデルを判定役にしているので、Standard との差を測り直すのが次(判定用のセットで 225 → 228・229/297
  だった。docs/adr/0086)。
- 今の候補の外れの大半は、どの AI でも文の確率だけでは選び分けられない。伸ばすには、選ぶ AI を Asteria の間違え方で
  追加学習する方が見込みがある。

結果のファイル: `D:\Asteria\builds\gpu-models\vote\`(`qwen3sw`・`llmjp4`・`llama31sw.jsonl`)。
