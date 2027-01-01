# 110: 古い入力欄(EDIT)でも、前の文を読んで変換する

- 仕様: `docs/SPEC.md` の REQ-10-2(カーソルの前の字を読む。読めないアプリでは、前の文なしで変換する)
- 前提: [カード 105](done/105-proofreading.md)(窓に字を尋ねる部品 `src/win32/tip/asteria_window_text.cc`)
- 規模の目安: 100 行くらい

## 目的

ブラウザーや WPF では、カーソルの前の文を AI に渡して変換している。EDIT の入力欄(WinForms の業務用アプリ、設定の窓、VB6 など)では、IME が
「前後の字を渡して」と頼んでも何も返ってこない(`IMR_DOCUMENTFEED` が 0。2026-12-27 に WinForms の TextBox でも確かめた)。そのときの手がかりは、直前に
決めた 4 文節だけ(`src/rewriter/lm_rewriter.cc` の `HistoryContextOf`)なので、前からある文章の途中に打つと、そこに何が書いてあるかを知らないまま変換する。
同じ文を打っても、アプリによって答えが変わりうる。校正で作った、窓に直接尋ねる部品を、ふだんの入力でも使う。

## 手順

1. `TipSurroundingText::Get` の古い方式の側で、`GetSurroundingTextImm32` が何も返さなければ、`AsteriaWindowSelection` と `AsteriaReadWindow` で前後の字を読む。
2. 打つたびに呼ばれるので、製品でも遅くならないかを測る。今の部品は、毎回、欄の全体を写す。手元で WinForms の TextBox から全体を写すと、10 万字で 0.03 ms、
   100 万字で 0.4 ms(Ryzen 7 5700X)。遅い欄があれば、前の数行だけを `EM_GETLINE` で読む(100 万字でも 0.005 ms)。
3. 変換中は、元の文の上に重ねて描いてあるだけなので、読む字に変換中の字は入らない。ほかのアプリと同じ所までを渡しているかを確かめる。

## 一緒に見ること

自分で字を描く昔の作り(ANSI)のアプリでは、変換中の字の場所を尋ねるとき(`IMR_QUERYCHARPOSITION`)の「何文字目か」も、字でなくバイトで数える決まり。
`src/win32/tip/tip_ui_handler_conventional.cc` の `AsteriaAskPositions` は字の数で尋ねているので、このようなアプリでは、2 つ目より後ろの文節で一覧がずれるはず
(コードを読んで気づいた。試すアプリがなく、まだ確かめていない)。`IsWindowUnicode` で見分けて、頭からのバイト数に直して尋ねる。試すには、アプリの表の `own` を
`RegisterClassA` の窓でも作る。

## 完了条件

- [ ] WinForms の TextBox で、前の文がある所に打った文の答えが、Edge で打ったときと同じになる(`app_matrix.py` に足す)
- [ ] 1 打鍵の時間が、10 万字の欄でも前と変わらない
- [ ] 伏せ字の欄の字は読まない
