<h2 align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe">⬇ Asteria-Setup.exe をダウンロード</a>
</h2>

<p align="center">
  <strong>Windows 10 / 11・64bit</strong>　·　無料・オープンソース　·　前の文まで読む AI が、PC の中だけで変換します
</p>

## v5.17.0 で変わったこと

### 言葉の間違いの直し方が、1 回目の Space で見えます

- **間違いのある文を変換すると、候補の一覧がすぐに開きます。** 「明日の会議には来れると思います」と打って Space を押すと、「来れると」のすぐ下に、正しい形の「来られると」と、「「ら」を抜かない形」という理由が出ます。前は、もう一度 Space を押すまで見えませんでした。
- **直し方は変わりません。** もう一度 Space を押すと直ります。そのままでよければ、Enter で打ったとおりに入ります。間違いのない文では、これまでどおりです。
- **どこが変わるかが、色で分かります。** 直すと変わる字だけが、オレンジ色の太字になります。「来られると」なら「ら」だけです。

### 候補の一覧が見やすくなりました

- 言葉の間違いがあるときは、打ったとおりの言葉と正しい形を上にまとめ、ほかの候補とは線で分けます。
- 選んでいる行の虹色を薄くしました。暗い配色では、候補の右に出る説明の字を明るくしました。どちらも、すべての一覧で変わります。

## 最近のおもな改善（v5.6〜v5.16）

- **変換**: 前の文と文の意味を見て、AI が候補を選び直します。約 94 万語の新しい名前や言葉も足しました。
- **打ち間違い**: キーの押し間違い、抜け、余分、入れ替わりを推し量って直します。長い文でも直します。
- **直し方**: 変換した後にもう一度 Space を押すと、間違っていそうな言葉から順に変わります。矢印キーで動かなくても直せます。
- **言葉の間違い**: 「来れる」「汚名挽回」のような間違いに、ひらがなで打っているうちから赤い点線が付きます。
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
