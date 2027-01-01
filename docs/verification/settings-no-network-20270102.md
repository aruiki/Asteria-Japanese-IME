# 設定画面の表示部品の通信をなくす(2027-01-02)

[#541](https://github.com/aruiki/Asteria-Japanese-IME/issues/541)、[ADR 0137](../adr/0137-settings-window-without-network.md)。Windows サンドボックスに
Asteria を入れ、設定画面を開いたまま 2 分おき、表示部品(`msedgewebview2.exe`、159.0.4402.78)の TCP の接続を 10 秒ごとに見た。

| | 接続 |
| --- | --- |
| 今まで | 開いた直後から、Microsoft のサーバー 4 か所の 443 番。2 か所は SmartScreen(証明書の名前が `smartscreen.microsoft.com`)、2 か所は Edge(`edge.microsoft.com`) |
| 直した版 | なし |

直した版でも、設定画面はホームから同じように出る。
