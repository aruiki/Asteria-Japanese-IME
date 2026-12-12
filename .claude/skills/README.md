# スキル(Claude Code)

この 2 つは [obra/superpowers](https://github.com/obra/superpowers) のスキルを、そのまま写したもの
(コミット `522986dabe61efd8bee711a6ffe30df679cf6195`、2026-12-12 取得。MIT、`LICENSE-superpowers`)。中身は変えていない。

| スキル | 使う場面 |
| --- | --- |
| `systematic-debugging` | 誤変換・テストの失敗・おかしな動きを直す前に、原因を突き止める |
| `verification-before-completion` | 「直った」「通った」と言う前に、確かめた結果を示す |

Asteria での読み替え:

- 「確かめる」は `AGENTS.md` の「確かめ方」の道具で行う。誤変換は `mozc/tools/session_eval.py`(実際の変換の経路)で
  再現し、直した後に同じ道具で前後を比べる。利用者の学習が絡むときは `--seed-profile`。
- `systematic-debugging` が名前を出す `superpowers:test-driven-development` は入れていない(精度の評価セットで
  確かめながら直す進め方と合わないため)。失敗するテストは、直したい形が単体テストで書けるときに書く。
- `find-polluter.sh`・`condition-based-waiting-example.ts` は元のリポジトリの例(npm 用)。Asteria では使わない。

取り直すときは、同じ場所のファイルを新しいコミットのものに置き換え、上のコミットを書き換える。
