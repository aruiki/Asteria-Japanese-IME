<h2 align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe">⬇ Asteria-Setup.exe をダウンロード</a>
</h2>

<p align="center">
  <strong>Windows 10 / 11・64bit</strong>　·　無料・オープンソース　·　前の文まで読む AI が、PC の中だけで変換します
</p>

## v5.21.0 で変わったこと

### オンとオフのキーを、好きなキーにできます

- **設定の「入力」→「キー」で、「オンとオフを切り替える」「オンにする」「オフにする」「書いた文字を変換し直す」のキーを選べます。** ＋ を押してから、使いたいキーを押します。
- **CapsLock も使えます。** 半角/全角の代わりに CapsLock で切り替える、といった使い方ができます。
- Mac のように、変換でオン、無変換でオフに決めておくこともできます。今どちらなのかを見なくても、押したとおりになります。

### AI を「高精度」と「軽量」から選べます

- **設定の「変換」→「AI モデル」で選びます。** 高精度は GPU を使い、軽量は GPU を使いません。選ぶとすぐ替わります。
- 使える GPU がない PC では、今までどおり軽量で動きます。
- 「内蔵 GPU で AI を動かす」はなくしました。専用 GPU のない PC でオフにしていた人は、軽量で始まります。

### 打っている途中の候補を、出さないようにできます

- **設定の「変換」→「入力中の予測を出す」をオフにすると、打っている途中に候補の窓が出ません。** Space の変換は変わりません。

### ほかに変わったこと

- **「貴社の記者が汽車で帰社した」のように、同じ読みの言葉が続く文を、違う言葉で変換するようにしました。** 「記者の記者が記者で記者した」になっていました。
- **変換している言葉の目印を、青い線と薄い青の背景にしました。** 前の黒い線より見つけやすくなります。Chrome や Edge などでは、線だけです。
- **Word と Outlook の本文で、折り返した文に候補の窓が重なるのを直しました。** 手元に Word がないため、Word そのものではまだ確かめていません。
- **打たない間、GPU のメモリを空けられます。** 設定の「一般」でオンにします（はじめはオフ、専用 GPU のある PC だけ）。
- **MultiType は、日本語と分かるまで、打った英字のまま出すようにしました。** ひらがなで始めたいときは、「打ち始め」で選べます。MultiType の設定は「変換」のページへ移しました。

## 最近のおもな改善（v5.6〜v5.21）

- **変換**: 前の文と文の意味を見て、AI が候補を選び直します。約 94 万語の新しい名前や言葉も足しました。
- **打ち間違い**: キーの押し間違い、抜け、余分、入れ替わりを推し量って直します。長い文でも直します。
- **直し方**: 変換した後にもう一度 Space を押すと、間違っていそうな言葉から順に変わります。矢印キーで動かなくても直せます。
- **言葉の間違い**: 「来れる」「汚名挽回」のような間違いに、ひらがなで打っているうちから赤い点線が付きます。Space で変換したときも、Tab で候補を選ぶときも、直し方と理由が出ます。
- **英語と数字**: ローマ字のまま打った英単語や英語の名前を、文の途中でも英語で出します。数字と英字は半角で、「1638」からは「16:38」も出ます。
- **MultiType**: 設定の「変換」でオンにすると、半角/全角を押さずに日本語と英語を続けて打てます。
- **待ち時間**: 変換の速さと正確さの釣り合いを、設定の「思考時間」で 8 段階から選べます。
- **GPU のない PC**: 軽くて正確な AI で変換します。
- **見た目**: 候補の窓と設定画面の色を、暗い・明るい・Windows に合わせる、から選べます。

**[版ごとの変更をすべて見る](https://github.com/aruiki/Asteria-Japanese-IME/blob/main/docs/CHANGELOG.md)**

## インストール

1. 上の **Asteria-Setup.exe** を開き、「インストール」を押します。本体（約 1.6 GB）はインストール中にダウンロードします。
2. 終わったら、**Windows + Space** で「Asteria日本語入力」を選びます。

古い版が入っていても、そのまま上から入れられます。入れている間は文字を打たずに待ってください。打てなくなったアプリがあれば、開き直すと打てます。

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
