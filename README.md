<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/hero-dark.png">
    <img src="docs/images/readme/hero-light.png" alt="正確で、美しい。Windows の AI 日本語入力、Asteria。「飼っている猫が最近太ってきた。」と変換した画面に、候補の窓が開いている。1 番目は「飼っている」、2 番目は「買っている」" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe"><img src="docs/images/readme/button.png" alt="無料でダウンロード" width="260"></a>
</p>

<p align="center">
  Windows 10 / 11 · 完全無料・オープンソース · アカウント登録なし
</p>

<p align="center">
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases/latest"><img alt="最新版" src="https://img.shields.io/github/v/release/aruiki/Asteria-Japanese-IME?label=%E6%9C%80%E6%96%B0%E7%89%88&labelColor=1d1d1f&color=6366f1"></a>
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/releases"><img alt="ダウンロード数" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fstemstudio.dev%2Fapi%2Fasteria-stats%3Fformat%3Dbadge"></a>
  <a href="LICENSE"><img alt="ライセンス AGPL-3.0" src="https://img.shields.io/badge/%E3%83%A9%E3%82%A4%E3%82%BB%E3%83%B3%E3%82%B9-AGPL--3.0-ec4899?labelColor=1d1d1f"></a>
</p>

<p align="center">
  <a href="https://asteria.stemstudio.dev/">公式サイト</a>
  &nbsp;·&nbsp;
  <a href="docs/USER_GUIDE.md">使い方</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/issues/new/choose">不具合・誤変換の報告</a>
  &nbsp;·&nbsp;
  <a href="https://asteria.stemstudio.dev/support?from=readme">応援する</a>
</p>

<br>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/cards-dark.png">
    <img src="docs/images/readme/cards-light.png" alt="変換が正確：前の文まで AI が読んで、漢字を選びます。画面が美しい：候補の窓も設定も、明るい色と暗い色で。PC の中だけで動く：打った文章を、外へ送りません" width="100%">
  </picture>
</p>

<br>

## 変換は、正確に。

ふつうの文を 801文 変換して、直しが要ったのは **10文** でした。

名前や専門用語の多い文にも、打ち間違いにも強い IME です。下の数字は、Space で最初に出た変換が正しかった割合です。

| 問題 | Asteria | ほかの最高 | Microsoft | Google |
| --- | ---: | ---: | ---: | ---: |
| ふつうの文（801問） | **98.8%** | 98.8% | 92.1% | 90.1% |
| 名前・専門用語・数字の多い文（298問） | **98.0%** | 97.7% | 87.9% | 74.5% |
| 前の文で決まる文（200問） | **89.0%** | 81.0% | 47.0% | 48.5% |
| 打ち間違いのある文（503問） | **90.5%** | 75.7% | 15.1% | 14.5% |
| 日本語の問題すべて（2298問） | **95.2%** | 83.8% | 67.1% | 64.1% |

### 12 の IME で比べました。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/scatter-dark.png">
    <img src="docs/images/readme/scatter-light.png" alt="12 の IME の正解率の散布図。左は全体、右は右上の拡大。横はふつうの文、縦は名前・専門用語・数字の多い文。Asteria は 98.8% と 98.0%、Addy IME は 98.8% と 97.7% で、ほとんど同じ場所。Mozkey は 97.6% と 93.6%、Meltype は 97.6% と 93.3%、TEKITO は 96.0% と 94.3%、shunti IME は 95.8% と 90.6%。Microsoft IME・Copilot Keyboard・Beki IME・Sweet IME・Google日本語入力・Mozc は拡大の外にある" width="100%">
  </picture>
</p>

<sub>公開の問題集「<a href="https://github.com/Capitata-dev/ime-benchmark-system">IME Benchmark system</a>」での結果です。Asteria 5.18.1 は、開発者が GPU（RTX 3060）のある PC で測りました。GPU のない PC（5.20.0）では、すべての問題で 89.9% でした。Addy IME 1.4.0 は、<a href="https://github.com/sodane001/addy-ime">作者が測って公表した結果</a>で、上の 2 つの問題だけがあります。ほかの IME の数字は、問題集の公開結果（Capitata、CC BY 4.0）から。Mozkey は、AI の補正が入る 1.5 秒後に確定した結果です（ほかの公開結果は約 0.45 秒後）。散布図の目盛りは 0% から始まっていません。</sub>

<details>
<summary>測った条件と、ほかの IME の版</summary>
<br>

- Asteria は 2026年12月29日に、はじめの設定のまま、学習をオフにして測りました。正誤の判定を待っている出力は、不正解として数えています。
- GPU のない PC の数字は、5.20.0 を 2026年12月30日に測ったものです。配布元の判定表にない出力は開発者が判定しました。それを不正解として数えると 88.7% です。
- ほかの IME は 2026年12月12日〜23日に測られた版です。その後に新しい版が出ているものもあります。
  TEKITO 1.2.0、shunti IME 0.8.5、Meltype 1.8.0、Sweet IME 2.2.0、Microsoft IME 10.0.26100.9818、Copilot Keyboard 1.0.0.11040、Beki IME 0.81.0.1384、Google日本語入力 3.35.6350.0、Mozkey 1.4.0、Mozc 3.34.6345.100。
- Mozkey 1.4.0 の AI の補正は、はじめの設定では、打ち終わりの約 0.9 秒後に始まります。問題集の標準（約 0.45 秒後に確定）では補正が入る前の結果になるため、1.5 秒後に確定した公開結果を載せました。標準では、ふつうの文が 85.9%、名前・専門用語・数字の多い文が 65.8% です。
- 「ほかの最高」は、ほかの 11 の IME でいちばん高い数字です。上から Addy IME、Addy IME、Meltype、TEKITO、TEKITO です。TEKITO は、英語混じり用のモードでは 2298問で 84.6% でした。
- Addy IME 1.4.0 は、GPU を使わない IME です。2027年1月1日に作者が、キーを打つのと同じ並びを自動で送る方法で測り、上の 2 つの問題を合わせた 1,099問で 98.45% と公表しています。同じ 1,099問で、Asteria 5.18.1（GPU）は 98.54% でした。
- 英単語が混じる文は、表に含みません。打ち方によって、いちばん高い IME が変わります。
- 2298問のうち 200問（AJIMEE-Bench）は、以前から Asteria の調整に使っています。除いても 95.3% です。

[測り方と全結果](docs/verification/ime-benchmark-system-20261229.md)

</details>

### 同じ読みの使い分けでも、4 つのうち 3 つで上回りました。

「参加」と「傘下」のような、同じ読みの言葉を選び分ける問題が中心の、難しめの問題集です。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/bars-dark.png">
    <img src="docs/images/readme/bars-light.png" alt="4 つの問題集で、最初の変換が正しかった割合の棒グラフ。AJIMEE-Bench v2 は Asteria 86.8%、mitsume nano 76.4%。MCK-Bench は Asteria 86.5%、Exner LM 1.0 76.2%。文化庁「異字同訓」は Asteria 86.5%、zenz-v3.2-small 84.5%。HardBench は Asteria 76.5%、Genmai 90M v2.1.2 83.3%" width="100%">
  </picture>
</p>

HardBench では、Genmai が上でした。短い言葉の選び分けが、次の課題です。

<sub>Asteria 5.22.0 を、開発者が GPU（RTX 3060）のある PC で測りました。ほかの変換の数字は、配布元や作者が公表したもので、測り方は同じではありません。HardBench は、PC の中で動く変換だけで比べています。</sub>

<details>
<summary>GPU のない PC での結果と、測った条件</summary>
<br>

| 問題集 | GPU あり | GPU なし |
| --- | ---: | ---: |
| AJIMEE-Bench v2（628問） | 86.8% | 85.8% |
| MCK-Bench（400組） | 86.5% | 77.5% |
| 文化庁「異字同訓」の用例（200問） | 86.5% | 84.5% |
| KanaKanji-HardBench（400問） | 76.5% | 62.8% |

- 前の文を渡し、文を打ち終えて 0.7 秒待ってから Space を押した、最初の変換です。
- AJIMEE-Bench v2 は、628問のうち 498問を Asteria の調整に使っています。残りの 130問では、GPU ありが 78.5%、GPU なしが 75.4% でした。ほかの 3 つは、調整に使っていません。
- MCK-Bench は、同じ読みの言葉を使う文を組にして、組の全部が正しかったときだけ正解に数えます。
- HardBench では、クラウドの AI（OpenAI 6.2 Astra）に 97.5% という公開値があります。

[測り方と全結果](docs/verification/public-benchmarks-20270101.md)

</details>

### たとえば

```
katteirunekogasaikinnfutottekita.  →  飼っている猫が最近太ってきた。
githubnipusshusuru                 →  GitHubにプッシュする
arigatougozaimsu                   →  ありがとうございます
```

同じ読みでも、前の文で漢字が変わります。

| 前の文 | 「すぐにかいとうする」の変換 |
| --- | --- |
| 冷凍のピザを買った。 | すぐに**解凍**する |
| メールで質問が届いた。 | すぐに**回答**する |

英単語は、英字に切り替えずに打てます。1 か所の打ち間違いなら、多くは Space を押したときに直ります。

### 速さより、正確さを。

最速の IME は目指していません。打ち終えてすぐに Space を押すと、変換が出るまでに **0.2〜0.5 秒** ほどかかります。その間に、AI が前の文まで読んで漢字を選びます。もっと速いほうがよければ、設定のつまみで変えられます。

<sub>GPU（RTX 3060）のある PC で測った、中央値（0.23 秒）と、95% の文が収まった時間（0.45 秒）です。GPU のない PC では、もっとかかります。</sub>

### 動画で見る

<p align="center">
  <a href="https://aruiki.github.io/kanai/asteria-pv-evidence-v4.mp4">
    <img src="docs/images/pv-preview.gif" alt="「かっているねこがさいきんふとってきた。」と打って Space を押すと、Google日本語入力と Microsoft IME は「買っている猫」、Asteria は「飼っている猫」になり、Asteria の候補の窓が開く。続いて、ふつうの文 801文のうち直しが必要だった文は、Google日本語入力 79文、Microsoft IME 63文、Asteria 10文" width="100%">
  </a>
</p>

<p align="center"><sub>
  <a href="https://aruiki.github.io/kanai/asteria-pv-evidence-v4.mp4">▶ 紹介動画（36 秒・音あり）</a>　|　
  <a href="https://aruiki.github.io/kanai/asteria-v3-promo.mp4?v=20261111">▶ 実際の画面の録画（Word で 107 文字を Space 1 回で変換）</a><br>
  動画の例文は、Asteria だけが正解した問題から選びました。
</sub></p>

<br>

## 画面は、美しく。

選んでいる候補が、ひと目で分かります。候補には番号が付き、1〜9 のキーでも選べます。色は、明るい色と暗い色の 2 つ。Windows の設定に合わせて切り替わります。文字の大きさや行間、選んでいる行の色は、設定の「変換ウィンドウ」で変えられます。

<p align="center">
  <img src="docs/images/readme/both.png" alt="Asteria の候補の窓。左が明るい色、右が暗い色。候補の左に 1 から 9 の番号が付き、選んでいる「飼っている」の行に、青から桃色へ変わる淡い色が付いている" width="100%">
</p>

「来れる」「汚名挽回」のような言葉の間違いは、打っている途中に赤い点線で知らせます。直して変わる字だけがオレンジ色になり、理由も横に出ます（VS Code やコマンドプロンプトなど、点線が出ないアプリもあります）。書き終えた文章は、選んで変換キーを押すと、間違いを前から順に直せます。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/mistake-dark.png">
    <img src="docs/images/readme/mistake-light.png" alt="「明日の会議には来れると思います」の「来れると」に赤い点線が付き、候補の 2 番目に「来られると」と理由「『ら』を抜かない形」が出ている。もう一度 Space を押すと直る" width="100%">
  </picture>
</p>

速さと正確さのどちらを取るかは、つまみ 1 つで決められます。項目の横の「？」にカーソルを合わせると、どう変わるかが例つきで出ます。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/settings-dark.png">
    <img src="docs/images/readme/settings-light.png" alt="Asteria の設定画面の「変換」。明るい色と暗い色の 2 枚。AI 変換のオン・オフ、思考時間のつまみ、文章校正、変換プレビューなどが並ぶ" width="100%">
  </picture>
</p>

<br>

## 打ち方は、いつものまま。

Space で変換して、Enter で確定。覚え直すことはありません。

- 変換するのは、Space を押したときだけです。打っている途中に、文字が勝手に変わることはありません。ライブ変換が好みなら、設定でオンにできます。
- 最初の変換が違っていたら、もう一度 Space を押してください。間違っていそうな言葉から順に変わります。
- 「頂く / いただく」のように、どちらでもよい書き方は、続けて 2 回選んだほうに合わせます。
- 確定した文字も、選んで変換キーを押せば、変換し直せます。
- ローマ字でも、かな(JIS 配列)でも打てます。設定の「入力」にある「入力方式」で選びます。

くわしくは [使い方ガイド](docs/USER_GUIDE.md) にあります。

<br>

## インストール

1. **[Asteria-Setup.exe をダウンロード](https://github.com/aruiki/Asteria-Japanese-IME/releases/latest/download/Asteria-Setup.exe)** して開きます（約 1.1 MB）。
2. 「インストール」を押します。本体（約 1.6 GB）は、このときに受け取ります。
3. **Windows + Space** で「Asteria日本語入力」を選びます。

以前の版が入っていても、そのまま上から入れられます。開いているアプリを閉じる必要はありません。新しい版が出たら、パソコンを起動したときか設定画面を開いたときに、変わったところと一緒にお知らせします。勝手に入れ替わることはありません。

<details>
<summary>「WindowsによってPCが保護されました」と出たら</summary>
<br>

「詳細情報」→「実行」で続けられます。インストーラーにコード署名をしていないために出るもので、ウイルスが見つかったという意味ではありません。インストーラーが受け取る本体は、配布したものと一致しなければ使いません。

</details>

<details>
<summary>動作環境</summary>
<br>

| 項目 | 条件 |
| --- | --- |
| OS | Windows 10 1809 以降 / Windows 11（64bit、x64）。ARM 版の Windows では使えません |
| メモリ | 8 GB 以上 |
| ディスク | 約 1.7 GB（NVIDIA の GPU では約 2.2 GB） |
| GPU | 専用 GPU（ビデオメモリ 3 GB 以上）があれば、そこで AI を動かします。NVIDIA の GPU なら、高速化の部品（約 0.5 GB）も自動で入ります |

- 専用 GPU がない PC では、CPU で動く軽い AI で変換します。同じ読みの言葉の使い分けでは、GPU のある PC より正解率が下がります。内蔵 GPU で動かすこともできます（設定の「AI モデル」→「高精度」）。
- ビデオメモリが 3〜6 GB の専用 GPU では、直せる打ち間違いと、英字に切り替えずに打てる英単語が少なくなります。

</details>

<details>
<summary>変換の仕組み</summary>
<br>

1. Google日本語入力のもとになったオープンソースの変換エンジン（Mozc）が、辞書から候補を作ります。
2. AI（大規模言語モデル）が文の候補を足し、前の文も読みながら、どの文がいちばん自然かを採点します。
3. いちばん自然な文を、最初の候補にします。

AI が動かないとき（読み込みに失敗した、時間がかかりすぎたなど）は、辞書の候補で変換を続けます。

</details>

<br>

## プライバシー

AI も辞書も PC の中にあります。変換にインターネットは使いません。

| 項目 | 扱い |
| --- | --- |
| 打った文章 | 外へ送りません。前の文は、メモリの中だけに置きます |
| 学習した言葉 | この PC に保存します。設定の「学習・辞書」から、いつでも消せます |
| 直近の変換の記録 | はじめはオフです。オンにしたときだけ、この PC に残します |
| 利用状況や不具合の自動送信 | ありません |
| 新しい版の確認 | 1 日に 1 回、GitHub を見に行きます。打った文字や使い方の情報は送りません。設定で止められます |

<br>

## 応援する

Asteria は 1 人で作っています。よければ、[開発を応援するページ](https://asteria.stemstudio.dev/support?from=readme) をご覧ください。応援してもしなくても、使える機能は同じです。

<br>

## 支援してくださった方

[lemles](https://github.com/lemles)

<br>

## ライセンス

完全無料です。有料版も課金もありません。ソースはすべてこのリポジトリにあり、誰でも中身を確かめられます。

Copyright (C) 2026 aruiki, [stemstudio.dev](https://stemstudio.dev)。ライセンスは [AGPL-3.0](LICENSE) です。改変したものを配ったり、サービスとして使わせたりするときは、そのソースコードも同じライセンスで公開する必要があります（Mozc の部分は元の BSD-3-Clause のままです）。同梱しているものは [ライセンスの一覧](docs/licenses.md) にあります。

Asteria は Google日本語入力のもとになった Mozc をベースにしていますが、Google の公式製品ではありません。

<p align="center"><sub>紹介動画の音楽: House Vibez（Lily J、Mixkit）、効果音: Freesound（CC0）。実際の画面の録画の音楽: 「流るる時」（YouTube オーディオライブラリ）、打鍵音: NCPRIME（Pixabay）。</sub></p>
