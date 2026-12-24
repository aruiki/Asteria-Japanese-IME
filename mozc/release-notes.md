<h2 align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe">⬇ Asteria-Setup.exe をダウンロード</a>
</h2>

<p align="center">
  <strong>Windows 10 / 11・64bit</strong>　·　無料・オープンソース　·　前の文まで読む AI が、PC の中だけで変換します
</p>

## v5.14.0 で変わったこと

### 言葉の間違いを知らせます

- **「来れる」「汚名挽回」「シュミレーション」のような言葉の間違いに、赤い点線を引きます。** すぐ下に正しい形が出て、Tab で直せます。直した後も、Esc で打ったとおりに戻せます。打った文を勝手に変えることはないので、そのままでよければ、いつもどおり Enter で確定してください。
- **知らせるのは、次のような間違いです。** ら抜き（食べれる）、さ入れ（休まさせて）、二重敬語（おっしゃられる）、書き間違い（シュミレーション）、本来と違う言い回し（汚名挽回）、読み違い（ふいんき）、暦と合わない曜日（12月24日(火)）。
- 同じ間違いを、直さずに 2 回続けて確定すると、次からは知らせません。ら抜き・さ入れ・二重敬語は、違う言葉でも同じ間違いとして数えます。また知らせてほしいときは、設定の「言葉の間違い」を一度「何もしない」にしてから戻してください。
- **はじめから直しておくこともできます。** 設定の「変換」にある「言葉の間違い」で「自動で直す」を選ぶと、Space を押したときに、直った文が出ます。直したところにはオレンジの点線が付き、Esc で打ったとおりに戻せます。曜日の食い違いは、日付と曜日のどちらが違うのか分からないので、直さずに知らせます。知らせがいらない人は「何もしない」を選べます。

アプリや画面の配色によっては、点線が文字と同じ色になるか、出ないことがあります。コマンドプロンプトや PowerShell の画面では、点線は出ず、正しい形は間違いの真下ではなく文の先頭の下に出ます。

### 直した問題

- **正しく変換できたのに、候補の一覧が勝手に開く問題を直しました。** 「さむいですね」と打って「寒いですね」と出たのに、一覧が開いて「作務衣ですね」をすすめることがありました。
- **読み違いを教える「もしかして」から選んだ言葉を、覚えるようになりました。** 「ふせん」と打って「伏線」を選ぶと、次からは「伏線を」「伏線の」でも候補の前のほうに出ます。前は、選んでも覚えない言葉がありました。

### この版の受け取り方

- **v5.13.0 を使っている人は、何もしなくても入ります。** 自動の更新を止めていなければ、PC を使っていない間に入ります。はじめは一部の PC だけに配り、問題がなければ全部の PC に広げます。すぐに使いたい人は、上のボタンから入れてください。
- **v5.12.6 までの版を使っている人は、上のボタンから入れてください。** その次の版からは自動で入ります。

## 最近のおもな改善（v5.6〜v5.13）

- **変換**: 前の文と文の意味を見て、AI が候補を選び直します。約 94 万語の新しい名前や言葉も足しました。
- **打ち間違い**: キーの押し間違い、抜け、余分、入れ替わりを推し量って直します。長い文でも直します。
- **英語と数字**: ローマ字のまま打った英単語や英語の名前を、文の途中でも英語で出します。数字と英字は半角で、「1638」からは「16:38」も出ます。
- **待ち時間**: 変換の速さと正確さの釣り合いを、設定の「思考時間」で 8 段階から選べます。
- **GPU のない PC**: 軽くて正確な AI で変換します。
- **見た目**: 候補の窓と設定画面の色を、暗い・明るい・Windows に合わせる、から選べます。

**[版ごとの変更をすべて見る](https://github.com/aruiki/Asteria-Japanese-IME/blob/main/docs/CHANGELOG.md)**

## インストール

1. 上の **Asteria-Setup.exe** を開き、「インストール」を押します。本体（約 1.6 GB）はインストール中にダウンロードします。
2. 終わったら、**Windows + Space** で「Asteria日本語入力」を選びます。

古い版が入っていても、そのまま上から入れられます。

<details>
<summary><strong>「WindowsによってPCが保護されました」と出たとき</strong></summary>

<br>

Asteria のインストーラーはコード署名をしていないため、この画面が出ることがあります。ウイルスが見つかったという意味ではありません。
このページからダウンロードした **`Asteria-Setup.exe`** であることを確かめてから進めてください。

**1. <kbd>詳細情報</kbd> をクリック**

<p align="center"><img src="https://raw.githubusercontent.com/aruiki/Asteria-Japanese-IME/main/docs/images/smartscreen-1.png" alt="WindowsによってPCが保護されました の画面で、詳細情報を押す" width="500"></p>

**2. アプリ名がダウンロードしたファイルの名前であることを確かめて、<kbd>実行</kbd> をクリック**

<p align="center"><img src="https://raw.githubusercontent.com/aruiki/Asteria-Japanese-IME/main/docs/images/smartscreen-2.png" alt="詳細情報を開いた画面で、実行を押す" width="500"></p>

これで通常のAsteriaインストーラーが起動します。
**SmartScreenやMicrosoft Defenderを無効にする必要はありません。**

画面の意味は [Microsoft の説明](https://learn.microsoft.com/ja-jp/windows/apps/package-and-deploy/smartscreen-reputation) にあります。

> [!WARNING]
> Microsoft Defender などから**具体的な脅威名やマルウェア名**が表示された場合は、実行しないでください。

</details>

## 動作環境

- Windows 10 1809 以降 / Windows 11（64bit）、メモリ 8 GB 以上（16 GB 推奨）、空き容量 約 1.7 GB（NVIDIA の GPU では約 2.2 GB）
- GPU があれば自動で使います。なくても動きます。
- 打った文章は PC の外へ送りません。

[使い方と紹介](https://github.com/aruiki/Asteria-Japanese-IME#readme) ／ [不具合・誤変換を報告](https://github.com/aruiki/Asteria-Japanese-IME/issues/new/choose) ／ [ソースコード](https://github.com/aruiki/Asteria-Japanese-IME) ／ [セキュリティ](https://github.com/aruiki/Asteria-Japanese-IME/security/policy)
