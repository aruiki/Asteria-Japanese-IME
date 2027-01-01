# AI を動かす GPU を選ぶ設定(2027-01-02)

[ADR 0133](../adr/0133-choose-the-gpu.md)(REQ-6-7)。GPU が 2 つ以上ある PC で、AI を動かす GPU を設定から選べるようにした。

## 手元で確かめたこと

GeForce RTX 3060 が 1 枚の PC で、変換サーバーを単体で動かして見た。

| 設定の GPU の名前 | AI が動いた所 | 12 問の答え |
| --- | --- | --- |
| (なし) | GeForce RTX 3060(CUDA) | 基準 |
| NVIDIA GeForce RTX 3060 | GeForce RTX 3060(CUDA) | 同じ |
| ない名前(Radeon RX 7600) | 自動に戻り、GeForce RTX 3060(CUDA) | 同じ |

- 選び直すと、次の変換の前に読み直すこと(`//rewriter:lm_rewriter_test`)。
- 選んだ名前が設定に残り、文字列でない値は受け取らないこと(`//gui/config_dialog:kotori_settings_bridge_test`)。

## まだ確かめていないこと

- GPU が 2 枚ある本物の PC では試していない。
