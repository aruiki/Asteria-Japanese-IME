# 選んでいる文節の目印を、本物のアプリで確かめた(2026-12-30)

[ADR 0118](../adr/0118-focus-mark.md)、REQ-11-7。GitHub の使い捨ての Windows(windows-2025)に、[この変更の MSI](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52753861647) を入れ、キーを実際に送って試した。

## 確かめ方

`mozc/tools/app_matrix.py` の `focus_mark`。「hashi」を変換して、1 語だけのときに目印が付かないことを見る。次に「kokonosobayanohasihakitanai」を変換し、画面の画像から、
青い線があるか、線の上に背景の色が付いているか、そこの文字が読めるか(地の色と明るさの大きく違う点の数)を数える。

## 結果

| 入力先 | 青い線 | 背景 | 文字 | 1 語だけのとき |
| --- | --- | --- | --- | --- |
| メモ帳・古い形の入力欄(EDIT) | 付く | 付く | 読める | 付かない |
| Firefox(明るいページ・暗いページ) | 付く | 付く | 読める | 付かない |
| Chrome(明るいページ・暗いページ) | 付く | 付かない | 読める | 付かない |
| Edge(1 行の入力欄・文書の形の入力欄) | 付く | 付かない | 読める | 付かない |
| WPF の入力欄 | 付く | 付かない | 読める | 付かない |
| RichEdit・VS Code・コンソール | 今までと同じ(色を使わない) | | | |

- 言葉の間違いが選んでいる文節の中にあるとき、赤い点線は残る(`mistake_notice`。メモ帳・EDIT・WPF・Edge・Chrome・Firefox)。
- [最初の実行](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52758394356)では、`focus_mark` が Chrome と Edge と WPF で外れた。Chrome と Edge は、道具がブラウザーのタブの色(211, 227, 253)を目印の背景(207, 227, 255)と
  取り違えていた。WPF は、背景を使わないことを知らずに期待していた。道具を直し、[ブラウザーと EDIT](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52760878612)、[WPF](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/52761609892) で試し直した。
- 同じ実行で、ほかの操作は 14 種類の入力先で全部、1 回目で通った。折り返した文と候補の窓の重なり(`window_below_lines`)も、変わっていない。

部品の試験: `//win32/tip:tip_display_attributes_test`・`tip_enum_display_attributes_test`・`asteria_mistake_text_test`。

## 確かめていないこと

- Word・Outlook・一太郎など、試験の道具にないアプリでの見え方。
- 暗い配色を宣言しているサイト(`color-scheme: dark`)の Chrome と Edge。ソースでは、線の色も文字と同じになる。
