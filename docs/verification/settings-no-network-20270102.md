# 設定画面の表示部品の通信をなくす(2027-01-02)

[#541](https://github.com/aruiki/Asteria-Japanese-IME/issues/541)、[ADR 0137](../adr/0137-settings-window-without-network.md)。Windows サンドボックスに v5.22.0 を
入れ、同じデータのまま設定画面を続けて開いた。開いている間(1〜2 分)、表示部品(`msedgewebview2.exe`、159.0.4402.78)と設定画面の TCP の
接続を 0.5 秒ごとに見た。

| | 1 回目 | 2 回目から |
| --- | --- | --- |
| v5.22.0 | Microsoft のサーバー 3 か所 | 2 か所 |
| 直した版 | なし | なし(5 回) |

行き先は、開いた場所が安全かを確かめる SmartScreen(証明書の名前が `smartscreen.microsoft.com`)と、Edge(`edge.microsoft.com`、`outlook.com`)。

設定画面が出るまでの時間は、v5.22.0 と直した版で変わらない(サンドボックスで 8 回ずつ、中央値 0.35 秒と 0.33 秒)。前に見ていたページからも開く。

## 2 回目から 1 つ残っていた原因

部品のデータを 1 つずつ消して開き直した(60 秒ずつ)。`Local State` を消したときだけ、接続がなくなった。

| 消したもの | 2 回目の接続 |
| --- | --- |
| なし | 1 か所 |
| `Local State` | なし |
| `Default`(全部) | 1 か所 |
| `Default/Network` | 1 か所 |
| `Default/Preferences` | 1 か所 |
