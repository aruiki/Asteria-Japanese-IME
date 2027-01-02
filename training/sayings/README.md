# 言い回しの辞書の確かめ方

ひっかけ文と、続く言葉で決まる同音語の一覧 `crates/asteria-engine/src/sayings.txt`([ADR 0142](../../docs/adr/0142-sayings-dictionary.md))に行を足したときに使う。

1. 一覧に足す。足すのは、続く言葉でほぼ 1 つに決まるものだけ。続く言葉は、ほかの言葉の初めと重ならない所まで書く
   (`[くも]のす` だと「雲の隙間」も直してしまう。`[はし]をひろ` だと「橋を広げる」も)。
2. ふつうの文と書き方が合うかを数える。「違う」に出た文を読み、行を残すか、狭めるか、消すかを決める。

   ```powershell
   python -X utf8 training/sayings/check.py <読みと文の組の JSONL…>
   ```

   文は zenz-v2.5-dataset の llm-jp-corpus-v3 の部分を手元に切り出して使う(取り方は [連語の手順](../collocations/README.md) と同じく、Git には入れない)。
3. `cargo test -p asteria-engine sayings` と `python -X utf8 -m unittest discover -s training/sayings -p test_check.py` を通す。
4. 変換サーバーで、変えてはいけない文(雲の隙間、貴社に合った、カキフライとエビフライ)が変わらないことを見る。
