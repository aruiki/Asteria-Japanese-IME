# 公開されている 4 つの問題集で測った結果(2027-01-01)

Asteria v5.22.0 の変換の精度を、ほかの人が作って公開している問題集で測った。良い結果だけでなく、負けた結果も載せる。

## 結果

1 番目の候補が、配布元の正解のどれかと一致した割合。

| 問題集 | 問題数 | GPU あり | GPU なし | 公開されているほかの値 |
| --- | ---: | ---: | ---: | --- |
| AJIMEE-Bench v2 | 628 | **86.8%**(545) | 85.8%(539) | mitsume nano 76.4%、Sweet IME 75.2%、zenz-v3.1-small 73.2%、Mozc 40.6% |
| MCK-Bench(組ごと。主な指標) | 400 組 | **86.5%** | 77.5% | Exner LM 1.0 76.2%、Mozc 6.5% |
| MCK-Bench(文ごと) | 931 | **93.9%** | 89.3% | Exner LM 1.0 88.8%、Mozc 45.9% |
| 文化庁「異字同訓」用例(抜き出し) | 200 | **86.5%**(173) | 84.5%(169) | zenz-v3.2-small 84.5%(169) |
| 文化庁「異字同訓」用例(全件) | 1,522 | 80.4%(1,224) | 75.6%(1,150) | 比べられる値は見つけていない |
| KanaKanji-HardBench AFH-400 | 400 | 76.5%(306) | 62.8%(251) | OpenAI 6.2 Astra 97.5%、**Genmai 90M v2.1.2 83.25%**、mitsume medium 70.0%、Zenz v2.5 medium 54.0%、Google 日本語入力 29.5% |

- **ほかの値は、配布元かそれぞれの作者が公表したもの**(2027-01-01 に確認)。読みを直接渡すか、キーを打つかなど、測り方が同じではない。
  AJIMEE-Bench v2 の zenz と Mozc、MCK-Bench の Mozc は、前の文を渡さずに測った値。Asteria は前の文を渡している。
- MCK-Bench は、同じ読みの言葉を使う文を 2 つ以上組にして、組の全部が正解した割合を主な数字にしている。値は分野ごとの正解率の平均。
  95% の範囲は、GPU ありが 82.7〜89.9%、GPU なしが 73.1〜81.8%。**GPU なしと Exner LM 1.0(71.6〜80.1%)の差は、誤差の範囲。**
- MCK-Bench と HardBench の数字は、配布元の採点プログラムで出した。

## 負けているところ

- **KanaKanji-HardBench で、Genmai 90M v2.1.2 に 27 問負けた。** そのうち 26 問は、短い同音語を前の言葉から選ぶ問題の差。

  | 問題の種類 | Asteria(GPU あり) | Genmai 90M v2.1.2 |
  | --- | ---: | ---: |
  | 短い同音語(227 問) | 154 | 180 |
  | それ以外(173 問) | 152 | 153 |

  外れた 94 問を打ち直して候補の一覧を見ると、82 問は正しい言葉が一覧にあり、56 問は 2〜3 番目だった。言葉を知らないのではなく、選び間違いが多い。
  Genmai の作者は、開発中にこの問題集で何度も測り、初見の問題での評価ではないと書いている。
- **GPU なしの HardBench は、同じ mitsume medium を単体で使った公開値(70.0%)より低い。** 原因はまだ調べていない。

## 測り方

- 製品と同じ経路(`mozc/tools/session_eval.py --context`)で、読みをローマ字のキーにして 1 つずつ打ち、Space で出た 1 番目の文を見た。前の文は、アプリから渡す文として渡した。
- **打ち終えてから Space まで、0.7 秒待っている。** その間も AI が変換を進めるので、Space から候補が出るまでは 95% が 16 ms 以内だった(GPU なしの最大は 344 ms)。
  打ってすぐ Space を押すと、待ち時間はこれより長い。キーを間を空けずに送った判定用の文では、中央値 234 ms、95% の回で 453 ms(GPU あり。[記録](release-v5220-20270101.md))。
- PC は RTX 3060。「GPU なし」は、同じ PC で GPU を見えなくした。
- 中身は v5.22.0 の候補の版。公開までに直したのは、前に入力した文の候補だけで、この測り方の 1 番目の候補には関わらない。
- MCK-Bench の 2 問は、読みに英字(DNS、JR)があり、この道具では打てないので外れと数えた。
- **AJIMEE-Bench v2 は、初見の結果ではない。** 628 問のうち 498 問の外れを見て、数の書き方などの直し方を考えた([記録](ajimee-v2-20270101.md))。残りの 130 問(test)の中身は見ておらず、そこだけでは GPU ありが
  102 問(78.5%)、GPU なしが 98 問(75.4%)。
- MCK-Bench、異字同訓、HardBench は、調整に使っていない。測った後に、MCK-Bench と HardBench の外れた問の中身を見た。今後直すときは、別の文で効果を確かめる。

## 問題集

| 問題集 | 出どころ | 使った版(SHA-256 の先頭) | 利用条件 |
| --- | --- | --- | --- |
| AJIMEE-Bench v2 | [nyanko3141592/AJIMEE-Bench](https://github.com/nyanko3141592/AJIMEE-Bench) | `69a0dde4` | CC BY-SA 3.0 と CC0 |
| MCK-Bench | [xoughn/mck-bench](https://huggingface.co/datasets/xoughn/mck-bench) | `e80cfc84` | MIT |
| 文化庁「異字同訓」用例 | [AzooKeyKanaKanjiConverter の issue 387](https://github.com/azooKey/AzooKeyKanaKanjiConverter/issues/387)。文化庁の資料を加工したもの | 全件 `dde064ad`、200 件 `fab17acd` | CC BY 4.0 |
| KanaKanji-HardBench AFH-400 v3.3 | [fangquinlan/KanaKanji-HardBench](https://github.com/fangquinlan/KanaKanji-HardBench) | 問題 `d1a16c35`、正解 `ef313e41` | 記載が見つからない。問題は再配布しない |

異字同訓の「前の文」は、配布元が AI で作った文で、文化庁の資料にはない。

## まだ測っていないもの

- IME Benchmark system(v5.18.1 は 95.2% で、11 の IME の中の 1 位。[記録](ime-benchmark-system-20261229.md))を、v5.22.0 で測り直す。
- Microsoft Research IME Corpus(新聞の文 6,000)。
