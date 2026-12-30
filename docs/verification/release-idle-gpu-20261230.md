# 打たない間に GPU のメモリを空けるスイッチの確認(2026-12-30)

[ADR 0117](../adr/0117-release-idle-gpu.md)。GPU は RTX 3060(12 GB)。製品と同じセッション処理(`session_handler_main`)と、
[PR 470](https://github.com/aruiki/Asteria-Japanese-IME/pull/470) を取り込んだ `asteria_engine` で確かめた。GPU のメモリは、このプロセスの専用メモリだけを数えた。

## 切り替え

| したこと | GPU のメモリ |
| --- | ---: |
| 初めの状態(オフ)で変換し、100 秒休む | 1,911 MB のまま |
| 打たずにオンにする。5 秒後 | 1,911 MB |
| その 100 秒後 | 113 MB |
| オフに戻して変換し、100 秒休む | 1,907 MB のまま |

## 休んだ後の変換

「文章」の判定用の組(`asteria-passage-judge-20261027.json`)から、違う文を 72 文。オンにして「100 秒休む → 24 文」を 3 回。休まない(オフの)ときと比べた。

| | 1 番目の文が違う | 正解 | 休む間の GPU のメモリ | 休んだ後の 1 文目 | 休まないときの中央値 |
| --- | ---: | ---: | ---: | --- | ---: |
| ふつうの GPU | 0 / 72 | 57 → 57 | 1,911 → 113 MB | 312、469、407 ms | 281 ms |
| 小さい GPU の経路(`ASTERIA_ENGINE_MIN_VRAM_MB` で切り替えた) | 0 / 72 | 58 → 58 | 2,101 → 303 MB | 1,000、922、1,156 ms | 250 ms |

PR 470 を調べたときの測定では、読み直した直後の約 1 秒は、確かめる役の AI がまだいない。休んでは変換することを 780 文で繰り返すと、正解は 734 から 727 に減った。
初めをオフにした理由の 1 つ。

## モデルを読み直せないとき

休んでモデルが外れた後に、モデルのファイル 3 つ(genmai・tinyswallow・zenz-small)を隠して 36 文を変換し、ファイルを戻して 12 秒待ってから、別の 36 文を変換した
(待ち時間を短くするため、`KOTORI_LM_IDLE_UNLOAD=5` で 20 秒休ませた)。

| | 休まないときと 1 番目の文が違う | 正解(休まないとき) | 中央値 | GPU のメモリ |
| --- | ---: | ---: | ---: | ---: |
| 読めない間 | 4 / 36 | 28(27) | 157 ms | 93 MB |
| 戻した後 | 0 / 36 | 30(30) | 328 ms | 1,913 MB |

読めない間は、36 文とも mitsume が答えた(辞書の順の文は出ていない)。戻した後の 36 文のうち、読み直しの間に当たった 2 文も mitsume が答えた。隠すファイルが genmai と tinyswallow だけだと、エンジンは残った zenz-small を読んで変換する。

## 設定画面

見本のデータで開いて、明るい配色と暗い配色の絵を利用者に見せ、この見た目で決まった(2026-12-30)。検索では「VRAM」「GPU」で見つかる。
`//gui/config_dialog:kotori_settings_bridge_test`(初めはオフ、保存できる、知らせは出ない)と `//rewriter:lm_rewriter_test` は合格。

## アプリでの動き

スイッチを取り込んだ main の MSI([ビルド](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52747691173))を、GitHub の使い捨ての Windows に入れて、14 種類の入力先で
394 項目を試した([実行](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52752374151))。スイッチは初めのオフのまま。この Windows に GPU はないので、見たのは、ふだんの入力が変わっていないこと。

- いつも外れる項目はなかった。391 項目は 1 回目で通った。
- VS Code の 3 項目(`space_through_sentence`・`window_below_lines`・`mistake_tab`)は、1 回目に外れ、やり直しで通った。外れたときは、欄の文字がまだ空だったか、
  確定した後も候補の窓が残っていた。
- この 3 項目だけを、[同じ MSI](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52755381460) と [v5.20.0 の MSI](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52755398707) で
  9 回ずつ打ち直すと、どちらも 27 回すべて 1 回目で通った。スイッチで変わったところは見つからなかった。1 回目に外れた理由は分かっていない。

## 確かめていないこと

- 本当に GPU のメモリが小さい PC と、ほかのアプリがメモリを使い切っている PC。どちらも、環境変数やファイルを隠すことで真似た。
- AMD・Intel の GPU。
