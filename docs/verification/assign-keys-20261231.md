# 好きなキーの割り当ての確認(2026-12-31)

[ADR 0121](../adr/0121-assign-keys.md)、REQ-11-8。

## 部品の試験

- Mozc の `keymap_test`・`key_info_util_test`・`session_test`・`keyevent_handler_test`・`kotori_settings_bridge_test`: すべて通った。
- 設定画面を開いて押す試験: CapsLock を足す、× で外す、Esc でやめる、変換を「オンにする」へ移すと「書いた文字を変換し直す」に Shift+変換が入る。英字と Ctrl+C は断る。

## 実際のアプリ

GitHub の使い捨ての Windows(英語配列、Windows Server 2025)で、CapsLock を「切り替える」、変換を「オンにする」、無変換を「オフにする」にし、半角/全角を外して打った(`mozc/tools/app_matrix.py` の `chosen_keys`)。

[最後の組み立て](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52947840016)では、7 つの操作が、5 種類のアプリのすべてで 1 回目から通った([結果](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52951615078))。

| 操作 | 標準の入力欄 | メモ帳 | WPF | Edge | コマンドの窓 |
| --- | --- | --- | --- | --- | --- |
| CapsLock で切って、戻す。大文字の固定は残らない(`caps_toggles`) | ○ | ○ | ○ | ○ | ○ |
| CapsLock のすぐ後に打つ(`caps_then_type`) | ○ | ○ | ○ | ○ | ○ |
| 手で押すときのように、少し長めに押す(`caps_by_hand`) | ○ | ○ | ○ | ○ | ○ |
| 押し続けても 1 回だけ切り替わる(`caps_held`) | ○ | ○ | ○ | ○ | ○ |
| 英数キー(日本語配列の CapsLock)で切り替わる(`eisu_toggles`) | ○ | ○ | ○ | ○ | ○ |
| 変換でいつもオン、無変換でいつもオフ(`fixed_keys`) | ○ | ○ | ○ | ○ | ○ |
| 外した半角/全角では切り替わらない(`removed_key`) | ○ | ○ | ○ | ○ | ○ |

ふだんの操作の表も、ふつうの 441 項目・MultiType の 500 項目([結果](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52951618516))がすべて 1 回目から通り、打っている間の更新は 16 台とも通った。

### 見つけて直したこと

英語配列の CapsLock は、IME に届く前に Windows が大文字の固定を切り替えるので、使った後にもう一度押したことにして戻す。押し続けている間の繰り返しを、新しく押したものと数えないようにする所で、アプリごとの違いに 3 回当たった。

| 回 | 見分け方 | 外れた所 |
| --- | --- | --- |
| [1](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52923540856) | 使ってから 1.1 秒の間を、離したこと(`OnKeyUp`)が届くまで捨てる | メモ帳・標準の入力欄・WPF は `OnKeyUp` を呼ばないので、すぐの 2 回目が効かない |
| [2](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52931005020) | 離したことを `OnTestKeyUp` でも見る | メモ帳では、戻すために送ったキーを利用者が離したものと取り違え、押し続けると何度も切り替わる |
| [3](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52944034599) | 繰り返しの印(`KF_REPEAT`)だけで見る | WPF は印を渡さないので、押し続けると何度も切り替わる |

今は、印があるか、離すまでの間なら、繰り返しとみなす(`src/win32/tip/tip_keyevent_handler.cc`)。

## 確かめていないこと

- 日本語キーボードの実物の CapsLock。英数キーとして届くので、英数キーを送って試した(`eisu_toggles`)。
