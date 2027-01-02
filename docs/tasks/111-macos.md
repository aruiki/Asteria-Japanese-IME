# 111: Mac(Apple シリコン)で使える版を作る

- 仕様: SPEC 10.2、REQ-4-3、REQ-10-8
- 前提: なし

## 目的

AI の変換が Metal で動く Mac 版を作り、手元の Mac で日常の入力ができるようにする。作りと理由は [ADR 0128](../adr/0128-macos.md)。

## 段階

1. Rust のエンジンを Metal で動かす([記録](../verification/macos-engine-20270101.md))
2. Mozc の変換サーバーを Mac でビルドする(`mozc/patches/mac/`、[記録](../verification/macos-converter-20270101.md))
3. 入力部と pkg([記録](../verification/macos-ime-20270101.md)。導入、アプリでの入力、更新、削除、入れ直しまで確かめた)
4. Windows 版にあって Mac 版にない機能を足す。間違いの赤い点線、校正、MultiType(1 つの PR にまとめる)
   ([記録](../verification/macos-mistake-mark-20270101.md)。点線はテキストエディットで確かめた。Slack では出ない)
   - 校正: 作った([ADR 0128](../adr/0128-macos.md))。テキストエディット・Slack・試験用のアプリで確かめた。ブラウザーでの確認が残り
   - MultiType: 作った([記録](../verification/macos-ime-20270101.md)の「MultiType」)。試験用のアプリで確かめた。かな入力をアプリで打つことと、ブラウザーでの確認が残り
5. 試験版を公開する。pkg は GitHub Actions で作る([ADR 0144](../adr/0144-macos-release.md))。新しい版が出たら知らせる([ADR 0145](../adr/0145-macos-update-notice.md))
6. M1 の Mac と、メモリ 8 GB の Mac で確かめ、重ければ軽くする(1〜4 の後)

## 今回しないこと

自動の更新、Intel の Mac、Apple の署名と公証。

## 完了条件

- [x] エンジンの精度と速さを Metal で測り、Windows の記録と比べる
- [x] Mozc の単体テスト(Windows 専用のものを除く)が Mac で通る
- [x] `eval_all.sh`・`session_eval.py` の結果を記録する
- [x] pkg の導入・入力・削除を確かめる
- [x] テキストエディット・Safari・Chrome・Terminal・VS Code・Slack で、文字の消失・二重入力・順番の入れ替わりがない
