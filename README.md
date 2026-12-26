<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/crescent.png">
    <img src="docs/images/asteria-icon-240.png" alt="Asteria" width="96">
  </picture>
</p>

<h1 align="center">ローマ字で打つだけ。漢字は AI が選ぶ。</h1>

<p align="center">
  Google日本語入力（Mozc）ベースで、LLM（大規模言語モデル）が文脈を読んで漢字を選ぶ Windows の日本語入力。<br>
  完全無料・オープンソースです。<sub>（Google の公式製品ではありません）</sub>
</p>

<p align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest"><img alt="最新版" src="https://img.shields.io/github/v/release/aruiki/Asteria-Japanese-IME?label=%E6%9C%80%E6%96%B0%E7%89%88&color=111C2D"></a>
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases"><img alt="ダウンロード数" src="https://img.shields.io/github/downloads/aruiki/Asteria-Japanese-IME/total?label=%E3%83%80%E3%82%A6%E3%83%B3%E3%83%AD%E3%83%BC%E3%83%89&color=111C2D"></a>
</p>

<p align="center">
  <a href="https://aruiki.github.io/kanai/asteria-pv-2026-12.mp4">
    <img src="docs/images/pv-preview.gif" alt="入力欄にローマ字を打ち、Space を押すと「昨日の会議で決まったことをメールで送ります」に変換され、候補の窓が出る。「ローマ字で打つだけ。漢字は、AI が選ぶ。」" width="100%">
  </a>
</p>

<p align="center"><sub>
  <a href="https://aruiki.github.io/kanai/asteria-pv-2026-12.mp4">▶ 紹介動画（42 秒・音あり）</a>　|　
  <a href="https://aruiki.github.io/kanai/asteria-v3-promo.mp4?v=20261111">▶ 実際の画面の録画（Word で 107 文字を Space 1 回で変換）</a>
</sub></p>

<h3 align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe">↓ 無料でダウンロード（Windows 10 / 11）</a>
</h3>

<p align="center"><sub>インストーラー約1.5 MB（本体の約1.6 GBはインストール中に受け取ります） · アカウント登録なし</sub></p>

---

AI のチャットに、日本語をローマ字のまま打ち込む書き方が広まっています。変換の候補を選ばずに打ち続けられて、打ち間違いも AI が察してくれるので、考えが途切れません。

ただ、それが使えるのは AI のチャット欄の中だけです。打った文はインターネットの向こうの AI に送られ、メールや Word では使えません。

Asteria（アステリア）は、その快適さを **Windows のすべてのアプリ** に持ってくる日本語入力です。ローマ字で打って Space を押すと、PC の中の LLM が直前の文まで読んで、文脈に合う漢字を選びます。

## いつもの IME と、何が違うか

打ち方は今までと同じで、Space で変換し、Enter で確定します。違うのは、Space を押したときに最初に出る候補です。

| | いつもの IME（Microsoft IME・Google日本語入力） | Asteria |
| --- | --- | --- |
| 前の文で決まる同音語 | まちがえやすい（300問で正解 45〜48%） | 前の文まで読んで選ぶ（同じ 300問で 91%） |
| 打ち間違い | 打ったとおりの読みで変換する | 1 か所の打ち間違いなら、多くは Space で直る |
| 英単語や英語の名前 | 英字に切り替えて打つ（そのまま打つと「ぎてゅb」） | `githubnipusshusuru` → 「GitHubにプッシュする」 |
| 打ち方 | Space で変換、Enter で確定 | 同じ。覚え直すことはない |

## こんな変換に、うんざりしていませんか

- 前後を読めば分かるはずの同音語を、毎回まちがえる。
- あるはずの言葉が、候補の一覧の下の方に埋もれている。

Asteria は、LLM が前の文まで読んでから最初の候補を決めます。Space を何度も押したり、候補の一覧を眺めたりする時間が減ります。

## 前の文で決まる同音語に強い

<p align="center">
  <img src="docs/images/pv-context.jpg" alt="同じローマ字「すぐにかいとうする」でも、前の文が「冷凍のピザを買った。」なら「すぐに解凍する」、「メールで質問が届いた。」なら「すぐに回答する」になる" width="100%">
</p>

同じ PC・同じ打ち方で、調整に使っていない問題を変換し、Space で出た最初の候補が正しかった割合を比べました。

| | Asteria | Google日本語入力 | Microsoft IME |
| --- | ---: | ---: | ---: |
| 前の文で正解が決まる同音語（300問） | **91%** | 45% | 48% |
| 日常の短い文（500問） | **95%** | 87% | 85% |

<sub>Asteria と Google日本語入力は 2026年11月、Microsoft IME は 2026年12月に同じ問題で測定。<a href="docs/verification/accuracy-realinput-20261111.md">測り方と全結果</a></sub>

## 英語の名前も、打ち間違いも

<p align="center">
  <img src="docs/images/pv-names.jpg" alt="githubnipusshusuru と打って Space を押すと「GitHubにプッシュする」、打ち間違えた arigatougozaimsu は「ありがとうございます」になる" width="100%">
</p>

- 英単語や英語の名前は、英字に切り替えずにそのまま打てます。`githubnipusshusuru` → 「GitHubにプッシュする」、`atarasiiuserdesu` → 「新しいuserです」。
  `nori`（のり）のように日本語としても読めるつづりは、日本語になることがあります。
- 1 か所の打ち間違いなら、多くは Space を押したときに直ります。`arigatougozaimsu` → 「ありがとうございます」。
- 最初の変換が違っていたら、もう一度 Space を押すと、間違っていそうな言葉から順に変わります。「ここの蕎麦屋の箸は汚い」→「ここの蕎麦屋の橋は汚い」。
  矢印キーで直したい言葉まで動かなくても直せます。設定で、文の先頭から変わる前の動きにも戻せます。
- 「来れる」「汚名挽回」のような言葉の間違いや、暦と合わない曜日には、打っている途中のひらがなのうちから赤い点線が付きます。
  - **Space で直す**: 変換すると候補の一覧が開き、正しい形と理由が 2 番目に出ます。もう一度 Space を押すと直ります。
  - **Tab で直す**: 打っている途中の候補にも、正しい形と理由がすぐ下に出ます。Tab を押していくと選べます。
  - 設定で、はじめから直しておくことも、知らせないようにすることもできます。

## 打ち方は、いつものまま

- 入力中に文字が勝手に変わることはありません。変換するのは Space を押したときだけなので、Enter の直前に変換が変わって誤って確定することもありません。
  LLM による文脈の読み取りは、ライブ変換をオンにしなくても働きます。ライブ変換が好みの人は、設定でオンにできます(既定はオフ)。
- 打っている途中の窓は、打った読みの続きになる言葉（ありがと → ありがとうございます）があるときだけ出ます。
  手を止めるたびに窓が出ることはありません。出し始める文字数（最初は 3 文字）は設定の「予測」で変えられます。
- LLM による文の続きの予測は、Tab を押したときだけ選べます。打っている途中に割り込みません。
- 候補は、LLM の結果ができてから出します。準備中の候補を先に出して、あとから差し替えることはしません。
- 確定した文字も、選んで変換キーを押せば変換し直せます。押しただけでは文字は変わらず、LLM の答えがすぐ下に並びます。
- 「お茶を頂く / いただく」「おすすめ / オススメ」のように、どう書いてもよい言葉は、あなたの書き方に合わせます。
  同じ書き方を続けて 2 回選ぶと、ほかの文でもその書き方を先に出します。別の書き方を選べば、すぐにやめます。

## 打った文章は、PC の外へ出ない

<p align="center">
  <img src="docs/images/pv-local.jpg" alt="「この PC」の枠の中で、打った文字が AI（LLM）と辞書を通って候補の窓へ届く。インターネットへの線は PC の枠で止まっている" width="100%">
</p>

- LLM も辞書も PC の中にあり、変換にインターネットを使いません。
- 新しい版があるかを 1 日に 1 回、GitHub に見に行きます。設定で止めれば、それもしません。
- 打った文章を、Asteria のサーバーやほかの AI サービスへ送ることはありません。利用状況の送信や、自動の不具合報告もありません。
- LLM が前の文を読むために覚えておく内容は、メモリの中だけに置きます。学習（よく選ぶ候補など）は PC の中に保存し、設定の「学習と辞書」からいつでも消せます。
- 誤変換を見つけたときのために、直近の変換（読み・前の文・候補・確定した語）をこの PC に残す設定があります（既定はオフ）。直近の 20 件と、1 番目の候補から選び直した変換を 300 件まで残します。オンにしたときだけ保存し、外へは送りません。設定の「学習と辞書」から、確認・書き出し・消去ができます。

## 完全無料・オープンソース

有料版も課金もありません。ソースはすべてこのリポジトリにあり、誰でも中身を確かめられます。

Copyright (C) 2026 aruiki, [stemstudio.jp](https://www.stemstudio.jp)。ライセンスは [AGPL-3.0](LICENSE) です。改変したものを配ったり、サービスとして使わせたりするときは、そのソースコードも同じライセンスで公開する必要があります（Mozc の部分は元の BSD-3-Clause のままです）。

## 開発を支援する

Asteriaの開発には、AIであるClaudeのProプラン（月額20ドル）を利用しています。皆さまからいただいたご支援は、主にその利用料に充てさせていただきます。

現時点では、開発者個人でMaxプランを契約できるほどの資金的な余裕はありません。

それでも、できる限り開発を継続し、Asteriaをより良いものにしていきたいと考えています。

ご支援いただけると、開発を続ける大きな励みになります。

**[Claude の利用料を支援する](https://buy.stripe.com/cNi14m7jRdq005f0781ZS08)**

## 仕組み

次の順に変換します。

1. Google日本語入力のもとになったオープンソースの変換エンジンが、辞書から候補を作ります。
2. LLM が、別の辞書からも文の候補を作り、前の文も読みながら、どの文がいちばん自然かを採点し直します。
3. いちばん自然な文を、最初の候補にします。

LLM は PC の GPU で動きます。NVIDIA の GPU なら、インストーラーが高速化の部品も自動で入れます。専用の GPU がないノート PC などでは、内蔵 GPU で同じように動きます。GPU がまったくない PC では、CPU で動く軽い設定で変換します。LLM が動かないとき（読み込みに失敗した、時間がかかりすぎたなど）は、辞書の候補で変換を続けます。

速さと正確さのどちらを取るかは、設定画面の「思考時間」で選べます。設定画面は、スタートメニューやデスクトップの「Asteria」から開けます。

<p align="center">
  <img src="docs/images/settings.png" alt="Asteria の設定画面の「変換」。AI 変換のオン・オフ、思考時間のつまみ、ライブ変換や打ち間違いの補正、候補に出すものが並ぶ" width="80%">
</p>

## インストール

1. **[Asteria-Setup.exe をダウンロード](https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe)** して開きます（約 1.5 MB）。
2. 「インストール」を押し、Windows の確認を許可します。本体（約 1.6 GB）と、NVIDIA の GPU があれば高速化の部品（約 0.5 GB）をダウンロードして入れます。完了の画面が出たら終わりです。
3. **Windows + Space** で「Asteria日本語入力」を選びます。

インターネットを使うのは、インストールと更新のときだけです。

**新しい版が出たら、Windows の通知でお知らせします。** 「ダウンロード」を押すと、ブラウザーが新しい `Asteria-Setup.exe` を受け取ります。開くと、今の版の上から入ります。Asteria が勝手に受け取ったり、入れたりすることはありません。新しい版があるかは 1 日に 1 回確かめ、打った文字や使い方の情報は送りません。設定画面の「その他」でいつでも止められます。v5.15.0 までの版にはこのお知らせが届かないので、一度だけ、上のリンクから入れ直してください。

インストールの途中で、開いているアプリを閉じるよう求めることはありません。以前の版を入れている PC にも、そのまま上から入れられます。古い版の部品は自動で片付け、残ったファイルは Windows の再起動で消えます。

「WindowsによってPCが保護されました」という画面が出たら、「詳細情報」→「実行」で続けられます。インストーラーにコード署名をしていないために出るもので、ウイルスが見つかったという意味ではありません。インストーラーがダウンロードする本体は、配布したものと一致しなければ使いません。

<details>
<summary>動作環境</summary>

| 項目 | 条件 |
| --- | --- |
| OS | Windows 10 1809 以降 / Windows 11（64bit） |
| メモリ | 8 GB 以上 |
| ディスク | 約 1.7 GB（NVIDIA の GPU では約 2.2 GB） |
| LLM | 専用 GPU（ビデオメモリ 3 GB 以上）か内蔵 GPU で動かします。NVIDIA の GPU ではさらに速くなります。内蔵 GPU では PC のメモリを使います。GPU がまったくない PC は CPU で動く軽い設定になります。打ち間違いの直しと、英字に切り替えずに打った英単語は、ビデオメモリが 3〜6 GB の専用 GPU では、直せるものが少なくなります |

</details>

---

<p align="center"><sub>
  <a href="docs/USER_GUIDE.md">使い方と困ったとき</a>　|　
  <a href="https://buy.stripe.com/cNi14m7jRdq005f0781ZS08">Claude の利用料を支援</a>　|　
  <a href="https://aruiki.github.io/kanai/">公式サイト</a>　|　
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/issues/new/choose">不具合・誤変換の報告</a>　|　
  <a href="docs/licenses.md">ライセンス</a>
</sub></p>

<p align="center"><sub>紹介動画の効果音: Freesound（CC0）。実際の画面の録画の音楽: 「流るる時」（YouTube オーディオライブラリ）、打鍵音: NCPRIME（Pixabay）。</sub></p>
