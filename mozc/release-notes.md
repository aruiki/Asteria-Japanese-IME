<h2 align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe">⬇ Asteria-Setup.exe をダウンロード</a>
</h2>

<p align="center">
  <strong>Windows 10 / 11・64bit</strong>　·　無料・オープンソース　·　前の文まで読む AI が、PC の中だけで変換します
</p>

## v5.13.0 で変わったこと

### 変換

- **日本語に混ぜて打った英単語が、英語のまま出ます。** 英字に切り替えずに `atarasiiuserdesu` と打つと「新しいuserです」、`konopdfwohiraku` なら「このPDFを開く」になります。前の版は文の頭の単語しか見つけられず、「新しいうせrです」のような読めない文になりがちでした。GPU のない PC でも働きます。
- **打ち間違いを、もっと正しく直します。** 長い文の打ち間違いや、「おりまます」「ございまんせ」のような打ち間違いも直します。GPU のない PC でも、直せる打ち間違いが増えました。正しく打った言葉を打ち間違いと思って変えてしまうことは、ほとんどなくなりました。
- **「konna」「minna」のように n を 2 つで打つ人の文でも、AI が働くようになりました。** 今までは、この打ち方が 1 つあるだけで文の全体に AI が使われず、ほかの言葉の漢字まで選び間違えていました。
- **同じ読みの言葉の選び分けを良くしました。** 「昨日買った箸でお弁当を食べながら橋を渡った」のように、同じ読みの言葉が 1 つの文に 2 回出ても、それぞれに合う字を選びます。「事の次第」「けがが治っていない」も正しく出ます。
- **書き方の好みに合わせます。** 「お茶を頂く / いただく」「おすすめ / オススメ」「申し込み / 申込み」のように、どう書いてもよい言葉は、同じ書き方を続けて 2 回選ぶと、ほかの文でもその書き方を先に出します。別の書き方を選べば、すぐにやめます。
- **名簿に使える漢字が増えました。** 「𠮷田」「栁田」「德川」などの名字と、これまで出せなかった 1,288 字を候補に出します。

### 直した問題

- **速く打ったときに、文字が消えたり順番が入れ替わったりする問題を直しました。** 変換を待つ間に押した Enter や次の文字も、打ったとおりに入ります。
- **Chrome や Edge で、確定した直後の言葉がひらがなのまま入る問題を直しました。**

### 使い勝手

- **GPU のない PC で、待ち時間が短くなりました。** 「でんしゃ」で「田舎」が出るような、まれな字が先に出ることも減りました。
- **設定画面を 5 ページにまとめました。** 効いていなかった項目と、つまみの火花をなくしました。
- **新しい版が自動で入るようになりました。** 次の版からは、PC を使っていない間に自動で入ります。1 日に 1 回 GitHub を確かめるだけで、打った文字や使い方の情報は送りません。設定画面の「その他」でいつでも止められます。**この版だけは、いつもどおり手で入れてください。**
- **更新で受け取る量を減らしました。** AI などの変わっていない部品は受け取り直しません。次の更新からは、約 0.1 GB で済むことが多くなります。

## 最近のおもな改善（v5.6〜v5.12）

- **変換**: 前の文と文の意味を見て、AI が候補を選び直します。約 94 万語の新しい名前や言葉も足しました。
- **打ち間違い**: キーの押し間違い、抜け、余分、入れ替わりを推し量って直します。
- **英語と数字**: ローマ字のまま打った英単語や英語の名前を英語で出します。数字と英字は半角で、「1638」からは「16:38」も出ます。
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

SmartScreen や Microsoft Defender を無効にする必要はありません。画面の意味は [Microsoft の説明](https://learn.microsoft.com/ja-jp/windows/apps/package-and-deploy/smartscreen-reputation) にあります。

> [!WARNING]
> Microsoft Defender などから**具体的な脅威名やマルウェア名**が表示された場合は、実行しないでください。

</details>

## 動作環境

- Windows 10 1809 以降 / Windows 11（64bit）、メモリ 8 GB 以上（16 GB 推奨）、空き容量 約 1.7 GB（NVIDIA の GPU では約 2.2 GB）
- GPU があれば自動で使います。なくても動きます。
- 打った文章は PC の外へ送りません。

[使い方と紹介](https://github.com/aruiki/Asteria-Japanese-IME#readme) ／ [不具合・誤変換を報告](https://github.com/aruiki/Asteria-Japanese-IME/issues/new/choose) ／ [ソースコード](https://github.com/aruiki/Asteria-Japanese-IME) ／ [セキュリティ](https://github.com/aruiki/Asteria-Japanese-IME/security/policy)
