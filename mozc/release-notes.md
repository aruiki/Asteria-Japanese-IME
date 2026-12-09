<h2 align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/download/v5.9.0/Asteria-Setup.exe">
    ⬇ Asteria-Setup.exe をダウンロード
  </a>
</h2>

<p align="center">
  <strong>Windows 10 / 11・64bit</strong>　·　インストーラー約1.5 MB(本体はインストール中に受け取ります)　·　無料・オープンソース
</p>

<p align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest">
    <img alt="最新版" src="https://img.shields.io/github/v/release/aruiki/Asteria-Japanese-IME?label=%E6%9C%80%E6%96%B0%E7%89%88&color=111C2D">
  </a>
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases">
    <img alt="ダウンロード数" src="https://img.shields.io/github/downloads/aruiki/Asteria-Japanese-IME/total?label=%E3%83%80%E3%82%A6%E3%83%B3%E3%83%AD%E3%83%BC%E3%83%89&color=111C2D">
  </a>
  <img alt="Windows 10 / 11" src="https://img.shields.io/badge/Windows-10%20%2F%2011-111C2D?logo=windows">
  <img alt="オフライン動作" src="https://img.shields.io/badge/AI-%E3%82%AA%E3%83%95%E3%83%A9%E3%82%A4%E3%83%B3-536779">
</p>

## Asteria とは

前の文まで読む AI が、あなたの PC の中で変換を選ぶ Windows の日本語入力です。打ち方は今までと同じで、Space で変換し、Enter で確定します。

- **前の文で決まる同音語に強い。** 同じ PC・同じ打ち方で、調整に使っていない問題を変換し、最初の候補が正しかった割合を比べました。

  | | Asteria | Google日本語入力 | Microsoft IME |
  | --- | ---: | ---: | ---: |
  | 前の文で正解が決まる同音語（300問） | **91%** | 45% | 48% |
  | 日常の短い文（500問） | **95%** | 87% | 85% |

  <sub>Google日本語入力 3.34.6260 は 2026年11月、Microsoft IME は 2026年12月に同じ問題で測定。[測り方と全結果](https://github.com/aruiki/Asteria-Japanese-IME/blob/main/docs/verification/accuracy-realinput-20261111.md)</sub>
- **打った文章は PC の外へ出ません。** AI のモデルも辞書も PC の中にあり、変換にインターネットを使いません。パスワード欄では日本語入力にならず、学習もしません。
- **入力モードがアプリごとに戻りません。** アプリや入力欄を移っても、最後に切り替えた日本語・英字のモードを保ちます。
- **NVIDIA の GPU なら自動で速く。** インストーラーが NVIDIA の GPU を見分けて、AI を速く動かす部品も入れます。
- **完全無料・オープンソース。** 有料版も課金も、アカウント登録もありません。

> [!NOTE]
> インストーラーの実行時に Microsoft Defender SmartScreen の<br>
> **「WindowsによってPCが保護されました」**
> という画面が表示される場合があります。下の手順で続けられます。

## v5.9.0 で変わったこと

- **新しい名前や言葉を辞書に足しました。** 最近の人名・商品名・地名など、約 94 万語を足しました。
- **AI が辞書の正しい答えを崩しにくくなりました。** 前の文がない短い入力で、AI が一般的でない書き方を選ぶことがありました(「晴れ風」→「晴風」、「よろしくお願いします」→「宜しくお願いします」など)。AI がはっきり上回らないときは、辞書の答えを残します。AI が答えを変えたときは、辞書の答えを 2 番目の候補に置くので、Space をもう 1 回押せば届きます。
- **長い文章で、前の文をより長く読むようになりました。** 話題を決める言葉が 1〜2 文前にあっても届きます。
- **打っている間の AI の計算を減らしました。** ローマ字を打ちかけている間(「あしt」など)は、手が止まるまで先回りの変換を始めません。打っている間の AI の計算が約 4 割減り、GPU の負荷が下がりました。Space を押した後の待ちは変わりません。
- **設定画面の色を手直ししました。** スイッチの縁に反対側の色が出ていたのを直し、「Asteria について」の画面も黒と虹色にそろえました。

## v5.8.0 で変わったこと

- **見た目を黒と虹色にしました。** 設定画面・変換候補の窓・インストーラー・アイコンを、黒と落ち着いたグレーでそろえました。虹色は、オンになっているスイッチ、選んでいる候補や項目、月のマークにだけ使います。
- **変換候補の窓はいつも暗い色で表示します。** Windows を明るい色の設定にしていても、同じ配色になります。ハイコントラストを使っているときは、今までどおり Windows の色に合わせます。
- 変換の結果や速さは変わりません。

## v5.7.0 で変わったこと

- **「思考時間」を選べるようになりました。** 設定の「AI 変換」に「速い・標準・じっくり」のつまみを足しました。同じ AI のまま、考える量だけを変えます。「じっくり」では、変換の後にもう一度見直し、同音語の取り違え(「速く起きる」→「早く起きる」)やカタカナ語(「クラウドフレア」→「Cloudflare」)を直します。打ち間違いを含む文の正解は、速い 194・標準 202・じっくり 206(241 問中)でした。既定は「標準」で、今までと同じ動きです。
- **一覧にない英語もローマ字のまま出せるようになりました。** 「stemstudio」「iloveyou」のように、かなにならないローマ字を打ったとき、英字のままの候補も出します。

## v5.6.3 で変わったこと

- **打ち抜けも直すようになりました。** キーを抜かした打ち間違い(「充電が切れす」→「充電が切れそう」、「おうすぐ」→「もうすぐ」など)も直します。読みは合っているのに漢字が違う(「もうすぐつきます」→「もうすぐ着きます」)ことも減りました。打ち間違いを含む文の正解が 79% から 82% になりました。正しく打った文の結果は変わりません。
- **起動して最初の変換が速くなりました。** パソコンを起動して最初に変換するときの待ちが、約 1.3 秒から約 0.5 秒になりました。
- **変換の待ちがさらに短くなりました。** 打ってすぐ Space を押したときの待ちが、日常の文で中央値 約 200 ms から 約 140 ms になりました。変換の結果は変わりません。
- **ビデオメモリが 6 GB に満たない GPU でも、メモリがあふれないようにしました。** 4 GB の GPU などでは、AI の使うメモリを 3.9 GB から 2.1 GB に減らし、極端に遅くなるのを防ぎます。打ち間違いの直しと、ローマ字で打った英語の名前は、6 GB 以上の GPU で働きます。

(ここまでの数字は、専用 GPU のある PC で測ったものです。)

## v5.6.2 で変わったこと

- **打ち間違いの直しが強くなりました。** 打ち間違いで子音が残ったまま変換されていた文(「休みまs」「魚をtsる」など)も、正しい文に直します。打ち間違いを含む文の正解が 71% から 79% になりました(専用 GPU のある PC)。正しく打った文の結果と、変換の待ち時間は変わりません。
- **変換の待ちが短くなりました。** 打ってすぐ Space を押したときの待ちが、中央値 235 ms から 172 ms に、遅いとき(95%)は 500 ms から 328 ms になりました(専用 GPU のある PC)。変換の結果は変わりません。
- **ライセンスを AGPL-3.0 に変えました。** これまでどおり無料で使えます。改変したものを配るときは、ソースコードも公開する決まりになります。著作権の表示は「Copyright (C) 2026 aruiki, stemstudio.jp」です。

## v5.6.1 で変わったこと

- **打ち間違いを直すようになりました。** キーを 1 つ押し間違えた・抜かした・余分に押した・入れ替えたときに、打ったキーから正しい文を推し量って直します(「おそくあるかも」→「遅くなるかも」など)。正しく打った文は変えません。
- **ローマ字で打った英語の名前を英語にします。** 「github」「python」などを打つと、「GitHub」「Python」になります。日本語として読める語(「sake」→「酒」など)はそのままです。
- 打ち間違いを含む文の正解が v5.4.0 の 62% から 71% に、英語の名前は 0% から 75% になりました(専用 GPU のある PC)。

## v5.6.0 で変わったこと

- **AI がもう一度文を選び直すようになりました(専用 GPU のある PC)。** 辞書の候補に加えて、AI が別の文の候補も作り、前の文も見て選び直します。GPU のない PC は今までどおりの軽い設定で動きます。
- **v5.5 から更新できます。** v5.5.x を入れた PC でも、そのまま上から入れられます。古い版の部品と「インストールされているアプリ」の項目は自動で片付けます。
- **インストーラーが 1 つの小さな exe になりました。** 本体(約 1.6 GB)はインストール中にダウンロードします。

---

## インストールの流れ

1. 上の **Asteria-Setup.exe** をダウンロードして開きます(インターネットにつながった状態で)。
2. SmartScreen が出たら、**詳細情報 → 実行**（下の説明）。
3. **「インストール」** を押し、Windows の確認（UAC）を許可します。本体をダウンロードして入れ、完了の画面が出たら終わりです。
4. **Windows + Space** で「Asteria日本語入力」を選ぶと使えます。

「開いているアプリを閉じてください」と求めることはありません。
v5.5 から更新したときは、古い版のファイルが Windows の再起動で消えます。

---

## SmartScreenが表示された場合

> [!IMPORTANT]
> このGitHub Releaseからダウンロードした
> **`Asteria-Setup.exe`** であることを確認してください。

**1. <kbd>詳細情報</kbd> をクリック**

<p align="center"><img src="https://raw.githubusercontent.com/aruiki/Asteria-Japanese-IME/main/docs/images/smartscreen-1.png" alt="WindowsによってPCが保護されました の画面で、詳細情報を押す" width="500"></p>

**2. アプリ名がダウンロードしたファイルの名前であることを確かめて、<kbd>実行</kbd> をクリック**

<p align="center"><img src="https://raw.githubusercontent.com/aruiki/Asteria-Japanese-IME/main/docs/images/smartscreen-2.png" alt="詳細情報を開いた画面で、実行を押す" width="500"></p>

これで通常のAsteriaインストーラーが起動します。
**SmartScreenやMicrosoft Defenderを無効にする必要はありません。**

### なぜこの警告が出るの？

SmartScreenは、ウイルスの検査だけでなく、ダウンロードしたアプリや発行元に
**Windows上で十分な「評判（reputation）」があるか**も見ています。
Asteriaのインストーラーはコード署名をしていないため、この画面が出ることがあります。

**「WindowsによってPCが保護されました」＝「マルウェアが検出された」ではありません。**
[Microsoft公式：SmartScreenの評判について](https://learn.microsoft.com/ja-jp/windows/apps/package-and-deploy/smartscreen-reputation)

<details>
<summary><strong>安全性をさらに確認する</strong></summary>

<br>

- [ソースコード](https://github.com/aruiki/Asteria-Japanese-IME)
- [Security Policy](https://github.com/aruiki/Asteria-Japanese-IME/security/policy)
- インストーラーがダウンロードする本体は、配布したものと一致しなければ使いません。

AsteriaのAIモデル・辞書・日本語変換はPCの中で動き、
**入力した文章をAsteriaのサーバーや外部AIサービスへ送信しません。**

</details>

> [!WARNING]
> SmartScreenの「認識されないアプリ」という警告ではなく、
> Microsoft Defenderなどから**具体的な脅威名やマルウェア名**が表示された場合は実行しないでください。

---

## 動作環境

- Windows 10 1809 以降 / Windows 11（64bit）、メモリ 8 GB 以上（16 GB 推奨）、ディスク約 1.7 GB（NVIDIA の GPU では約 2.2 GB）
- AI は専用 GPU（ビデオメモリ 3 GB 以上）で動きます。GPU のない PC は CPU 向けの軽い設定で動きます。

[使い方と紹介（README）](https://github.com/aruiki/Asteria-Japanese-IME#readme) ／ [不具合・誤変換を報告](https://github.com/aruiki/Asteria-Japanese-IME/issues/new/choose)
