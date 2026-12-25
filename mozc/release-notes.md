<h2 align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe">⬇ Asteria-Setup.exe をダウンロード</a>
</h2>

<p align="center">
  <strong>Windows 10 / 11・64bit</strong>　·　無料・オープンソース　·　前の文まで読む AI が、PC の中だけで変換します
</p>

## v5.16.0 で変わったこと

### 言葉の間違いに、打っている途中で気づけます

- **ひらがなで打っているうちから、間違っているところに赤い点線が付きます。** 「あしたこれますか」と打つと、「これます」に線が付きます。前は、Space で変換した後にしか出ませんでした。
- **変換して、もう一度 Space を押すと直ります。** 「明日来れますか」→「明日来られますか」。どう違うかは、候補の一覧に「「ら」を抜かない形」のように出ます。間違いが 2 つ以上ある文も、まとめて直ります。そのままでよければ、いつもどおり Enter で確定してください。
- **すぐ下に出ていた小さな窓は、なくしました。** Tab キーは、いつもどおり候補を選ぶキーに戻りました。
- 線が付く間違いは、前と同じです。ら抜き（食べれる）、さ入れ（休まさせて）、二重敬語（おっしゃられる）、書き間違い（シュミレーション）、本来と違う言い回し（汚名挽回）、読み違い（ふいんき）、暦と合わない曜日（12月24日(火)）。設定の「言葉の間違い」で、はじめから直しておくことも、何も出さないこともできます。

赤い点線は、アプリが描きます。コマンドプロンプトや PowerShell の画面、VS Code、古い作りの入力欄では付きません。Edge や Chrome の背景が暗いページでは、赤ではなく文字と同じ色の点線になります。どちらの場合も、もう一度 Space を押せば直ります。

### 新しい版は、お知らせするだけになりました

- **Asteria が自分で新しい版を入れるのをやめました。** 新しい版が出ると Windows の通知が 1 回だけ出て、「ダウンロード」を押すとブラウザーが `Asteria-Setup.exe` を受け取ります。開くかどうかは、自分で決められます。前の版の自動更新の動きを、ウイルス対策ソフトがウイルスと判定したという報告（[425 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/425)）があったためです。
- **v5.15.0 までの版には、このお知らせが届きません。** 一度だけ、上のボタンから入れ直してください。設定・辞書・覚えた言葉は、そのまま残ります。

## 最近のおもな改善（v5.6〜v5.15）

- **変換**: 前の文と文の意味を見て、AI が候補を選び直します。約 94 万語の新しい名前や言葉も足しました。
- **打ち間違い**: キーの押し間違い、抜け、余分、入れ替わりを推し量って直します。長い文でも直します。
- **直し方**: 変換した後にもう一度 Space を押すと、間違っていそうな言葉から順に変わります。矢印キーで動かなくても直せます。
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
