# 段 1: 選び直しの手順を asteria-engine にまとめた前後で、評価の結果が同じか(2026-11-30)

docs/adr/0093 の段 1 の合格の基準「`asteria-ime-eval` の数値が今と完全に同じ」の記録。

## 条件

- 前: main(94b7bee)の `asteria-ime-eval`(docs/verification/engine-vs-ai-20261130.md の測定と同じ実行の report.json)。
- 後: 枝 `feat/engine-ffi` の `asteria-ime-eval`(`run` が `asteria_engine::Engine::choose` を通る)。
- どちらも `run --bundle "C:/Program Files/Asteria" --runtime-dir "C:/Program Files/Asteria" --tier standard`、
  辞書は導入済みの `data/system.dict`。AI なしは `--bundle` なし。RTX 3060、ほかに GPU を使うものなし。

## 結果

| セット | 件数 | AI あり Acc@1(前 → 後) | AI なし Acc@1(前 → 後) | 1 問ずつの違い |
| --- | ---: | --- | --- | ---: |
| homophone | 40 | 100.0% → 100.0% | 62.5% → 62.5% | 0 |
| daily | 81 | 100.0% → 100.0% | 80.2% → 80.2% | 0 |
| idioms | 25 | 100.0% → 100.0% | 84.0% → 84.0% | 0 |
| heldout | 300 | 98.7% → 98.7% | 82.7% → 82.7% | 0 |
| ajimee | 200 | 95.5% → 95.5% | 54.5% → 54.5% | 0 |

646 問 × AI あり・なしの全部で、1 番目の候補・正解の順位・上位 10 件の並びが前と同じだった。
