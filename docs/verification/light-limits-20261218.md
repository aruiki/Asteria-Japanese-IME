# 軽く動く限界を探る(2026-12-18)

利用者の方針(2026-12-18「むしろ軽量に動く限界を突き詰めた方が良い」)。GPU の経路(Standard)を、精度を保ったまま
どこまで軽くできるかを測った。この PC(RTX 3060)。精度は開発用 1127 問(`ab_suite.py`、converter_main)、
Space の待ちは session の経路で打ってすぐ Space(`--session --timing immediate`、日常・短文・ローマ字・文章の 682 問)。
GPU のメモリは nvidia-smi の使用量の、変換前からの増分の最大。モデルの差し替えは、インストール先を写したフォルダの
ファイルを入れ替えて行った(`D:\Asteria\builds\gpu-models\v-*`)。

## モデルを小さくする・外す

| 形 | 正解(1127) | GPU のメモリ |
| --- | ---: | ---: |
| 今(genmai q8_0 + TinySwallow Q5_K_M) | 1031 | 1.92 GB |
| genmai を Q4_K_M に(q8_0 から作り直し) | 1030 | 1.80 GB |
| genmai Q5_K_M | 1030 | 1.84 GB |
| genmai Q4_K_M + TinySwallow Q4_K_M(Q5_K_M から作り直し) | 1026 | 1.67 GB |
| genmai Q4_K_M + TinySwallow Q3_K_M | 1012 | 1.52 GB |
| TinySwallow なし | 1007 | 0.66 GB |
| genmai Q4_K_M、TinySwallow なし | 1009 | 0.51 GB |
| TinySwallow の代わりに sarashina2.2-0.5b(Q8_0) | 986 | 1.43 GB |
| TinySwallow の代わりに sarashina2.2-1b(Q8_0) | 978 | 2.05 GB |
| GPU を使わない(mitsume、`KOTORI_LM_DEVICE=cpu`) | 1004 | 0 GB |

- GPU のメモリの 3 分の 2 は TinySwallow。TinySwallow で約 +22 問。外した形(0.5〜0.66 GB)は、GPU を使わない
  mitsume の形とほぼ同じ正解数になる。
- 重みの点数の合わせ方は TinySwallow に合わせてあるので、別の LLM に替えると外さないより悪い。

## Space の待ち(682 問)

| 形 | 正解 | 中央値 / p95 |
| --- | ---: | --- |
| 今 | 648 | 125 / 359 ms |
| LLM の採点を使わない(`KOTORI_LM_LLM_TOP=0`、genmai Q4_K_M) | 646 | 125 / 328 ms |
| genmai Q4_K_M + TinySwallow Q4_K_M | 643 | 140 / 359 ms |
| GPU を使わない(mitsume) | 636 | **62 / 250 ms** |
| genmai の生成をやめて mitsume の上位 3 件を候補に(下) | 642 | 172 / 469 ms |

TinySwallow は待ちにはほとんど効いていない。

## エンジンの中の時間(`ASTERIA_ENGINE_TIME=1`、1127 問)

今の形で、選び直し全体(rank)の中央値 127 ms・p95 278 ms のうち、genmai の生成が 79 ms、TinySwallow の採点が
23 ms、genmai の採点が 8 ms。

| 形 | 正解 | rank 中央値 / p95 |
| --- | ---: | --- |
| 今 | 1031 | 127 / 278 ms |
| 生成をしない(`ASTERIA_LM_GEN=0`) | 986 | 64 / 133 ms |
| 生成をしないで mitsume の上位 3 件を候補に足す(`ASTERIA_MITSUME_N=3`) | 1023 | 75 / 161 ms |
| 同 8 件 | 1020 | 75 / 162 ms |
| `KOTORI_LM_BEAMS=2`・`ASTERIA_ENGINE_EFFORT=0` | 1031 | 変わらない(エンジンはこの値を見ない) |

- genmai の生成を mitsume(CPU、辞書の計算と同時)に替えると、選び直しの時間が 4 割減り、正解は 8 問減る。
- ただし session の経路では Space の待ちが延びた(125 → 172 ms)。mitsume は 1 つしかなく、打鍵ごとの先回りの変換と
  取り合うためと見られる。入れるなら、先回りの結果を読みで使い回すか、走っている mitsume を止める作りが要る。

## 結論

- GPU のメモリを減らすには TinySwallow を外すしかなく、そうすると正解が GPU を使わない形と同じになる。
  「GPU が少ない PC は mitsume の形で動かす」線引きを広げる(今は NVIDIA のドライバーがない PC だけ)のが一番軽い。
- 待ちを減らす本命は genmai の生成。mitsume に替える形は計算では 4 割減るが、session の経路の取り合いを直してから。

結果のファイル: `D:\Asteria\builds\gpu-models\`(`light`・`lat`・`lat2`・`lat3`・`knob1`・`knob2`)。

## その後(2026-12-19): Eco を mitsume の形に

上の結論の 1 つ目を入れた(docs/adr/0096 の追記)。設定の Eco で、GPU のある PC でも GPU を使わない。
新しい Eco は 682 問で 636(Standard 648)、Space の待ち中央値 78 ms(Standard 141 ms)、GPU のメモリは増えない。
結果のファイル: `D:\Asteria\builds\gpu-models\eco\`(`std`・`ecoseed2`・`ecoswitch`)、
`D:\Asteria\builds\gpu-models\light\`(`smallgpu`・`ecolike`)。

## AI を 1 組にし、GPU が起きる間を mitsume でつなぐ(2026-12-19)

GPU のある PC では、変換の AI が 2 組(エンジンの組と、Mozc 側の組)GPU に載っていた。Space の変換はエンジンの組だけで足りるので、Mozc 側の組は Tab の予測で使うときだけ読む。

また、しばらく GPU が計算していなかった後の打ち始め(GPU が休みから起きる途中)だけ、Space で GPU と mitsume に同時に選ばせ、GPU が 0.2 秒以内に答えなければ mitsume の答えを出す。打ち続けている間は GPU だけで選ぶ(いつも同時に回すと CPU を取り合い、ふだんの待ちが延びた)。

RTX 3060、4 つの組 682 文(daily・short-dev・romaji-clean-dev・passage-dev):

| 版 | 正解 | Space の待ち(中央値 / 95%) | GPU のメモリ(増えた分) |
| --- | --- | --- | --- |
| 前(2 組) | 648 | 141 / 359 ms | 4.1 GB |
| 1 組 | 648 | 141 / 359 ms | 2.6 GB |
| 1 組 + mitsume でつなぐ | 648 | 141 / 375 ms | 2.6 GB |
| (参考)いつも同時に回す | 648 | 156 / 375 ms | 2.6 GB |
| (参考)待ち始めてから mitsume を回す(0.1 秒) | 647 | 157 / 437 ms | 2.6 GB |

60 秒放置してから打ち始めたとき、GPU の最初の答えは 0.25〜0.30 秒かかった(続けて打っているときは 0.13〜0.22 秒)。同じとき mitsume も 0.26〜0.32 秒かかり、この PC では GPU より大きく速くはならなかった。mitsume の答えを出した回数は状態ファイルの `bridge=` に出る。止めるときは `ASTERIA_BRIDGE_MS=0`。
