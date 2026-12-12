# 0026: 実際に動いている AI の状態を設定画面に出す

- 状態: 採用
- 日付: 2026-09-30
- 関係: docs/adr/0022、0024、docs/IMPROVEMENT_PROPOSALS.md の案 08

## 問題

設定画面の GPU の表示は DXGI で調べた機器の情報で、AI が実際に動いているか(llama.cpp が GPU を使えたか、
モデルを読み込めたか)は分からなかった。AI 変換を有効にしても効いていないとき、理由が分からない。

## 決定

- 変換サーバーは、裏のスレッドでモデルを読み込むたびに、ユーザーのプロファイルの
  `kotori_ai_status.txt` に状態を書く(`LmRewriter::WriteStatus`)。1 行に 1 項目(キー=値)で、
  `state`(loading / llm / zenz / error / off)、`device`(GPU の名前か CPU)、`zenz`・`llm`(ファイル名)、
  `message`(読み込めなかったもの)。入力した文字は書かない。
- 設定画面は開いたときに読み、「AI の状態: 動いています(変換用の AI と日本語 LLM、GPU: …)」などを出す。
  ファイルがなければ「まだ分かりません(日本語を一度入力すると表示されます)」。
- 変換サーバーと設定画面は別のプロセスなので、IPC を変えずにファイルで渡す(最も変更が小さい)。
  評価(`KOTORI_LM_PRELOAD=0`)では書かない。

### 追記(2026-12-12): 変換で AI の結果を使えなかった理由

変換(Space など、文全体の候補がある最初の変換)ごとに結果を数え、次の 3 行を足す。入力した文字は書かない。
入力中の取り直しと、文節を切り直した後の変換は数えない。報告の診断情報(`base/kotori_diagnostics.cc`)にも出す。

- `conversion=ai:<数> learned:<数> skip:<数>`: AI の結果を使えた、利用者が同じ文で確定した文を出した、使えなかった。
- `conversion_skip=<理由>:<数> ...`: 使えなかった理由ごとの回数。
- `conversion_last_skip=<時刻> <理由> <ms>`: 最後に使えなかった 1 件(わざと AI に変えさせなかった理由は除く)。

| 理由 | 意味 |
| --- | --- |
| `loading` | AI のモデル(エンジン)を読み込んでいる途中だった |
| `busy` | 裏の計算がモデルを使っていて、0.3 秒以内に空かなかった |
| `timeout` | エンジンの計算が時間の上限を超えた |
| `engine_error`・`engine_empty`・`engine_failed` | エンジンが失敗した・文を返さなかった・読み込めなかった |
| `no_ai` | エンジンは答えたが AI の採点ができず、辞書の順のままだった |
| `no_model`・`cpu_long` | C++ の経路でモデルがなかった・GPU がなく読みが長かった |
| `user_dict`・`typo_kept`・`name_kept` | ユーザー辞書の語・打ち間違いの補正・手で足した名前を守った(わざと) |
| `other` | 上のどれでもない |

## 確認

- RTX 3060: `state=llm`、`device=NVIDIA GeForce RTX 3060`、zenz-v2.5-small と TinySwallow。
- `KOTORI_LM_DEVICE=cpu`: `state=zenz`、`device=CPU`、zenz-v2.5-medium(新しい Low)。
- 設定画面に「AI の状態: 動いています(変換用の AI zenz-v2.5-medium-q8_0.gguf、CPU で動作)。」と出る。
