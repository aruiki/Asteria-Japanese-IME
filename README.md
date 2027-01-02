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
  &nbsp;·&nbsp;
  <a href="https://github.com/aruiki/Asteria-Japanese-IME/issues/570">Linux 対応</a>
</p>

> **お詫びとお知らせ（2027年1月2日）**
> 以前この README および公式サイトに掲載していた他作 IME との比較図表は、開発者である私の一存で作成・掲載したものでした。その中で Mozkey 1.4.0 を AI 補正前の数値（約 0.45 秒後）のみで掲載し、本来の公開結果（1.5 秒後：ふつうの文 97.6%・名前や専門用語 93.6%）より大幅に低く見せてしまった誤りがあったほか、ほかのプロダクトについても測定条件・版・設計の違いを十分に考慮せず横並びで掲載していました。Mozkey の開発者様をはじめ、比較に掲載していたすべてのプロダクトの開発者様・関係者の皆さま、ならびに閲覧された皆さまに深くお詫び申し上げます。他作 IME との比較図表はすべて取り下げ、開発者自身が測定した Asteria 単体の計測値のみを掲載しています。[経緯とお詫びの全文](https://asteria.stemstudio.dev/notice)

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

下の数字は、公開の問題集「[IME Benchmark system](https://github.com/Capitata-dev/ime-benchmark-system)」（Capitata、CC BY 4.0）で、Asteria の Space 1 回目に出た変換が正しかった割合です。

| 問題 | Asteria (GPU) | Asteria (CPU) |
| --- | ---: | ---: |
| ふつうの文（801問） | **98.8%** | 98.4% |
| 名前・専門用語・数字の多い文（298問） | **98.0%** | 96.6% |
| 前の文で決まる文（200問） | **89.0%** | 85.0% |
| 打ち間違いのある文（503問） | **90.5%** | 70.8% |
| 日本語の問題すべて（2,298問） | **95.2%** | 89.9% |

<sub>Asteria 単体の開発者調べです。複数の IME を横断した公開データは、一次情報である「<a href="https://github.com/Capitata-dev/ime-benchmark-system">IME Benchmark system</a>」をご参照ください。</sub>

<details>
<summary>測った条件（Asteria 単体）</summary>
<br>

- Asteria 5.18.1（GPU・RTX 3060）は 2026年12月29日に、はじめの設定のまま、学習をオフにして測りました。正誤の判定を待っている出力（256件）は、不正解として数えています。
- Asteria 5.20.0（CPU・GPU 無効）は 2026年12月30日に測ったものです。配布元の判定表にない出力は開発者が判定しました。それを不正解として数えると 88.7% です。
- 2,298問のうち 200問（AJIMEE-Bench）は、以前から Asteria の調整に使っています。除いても GPU は 95.3% です。
- 問題集の出典: [IME Benchmark system](https://github.com/Capitata-dev/ime-benchmark-system)（Capitata、CC BY 4.0）。

[Asteria の測定結果と条件（公式サイト）](https://asteria.stemstudio.dev/status)

</details>

### 同じ読みの使い分け（4 つの公開問題集）

「参加」と「傘下」のような、同じ読みの言葉を選び分ける公開問題集での、Asteria 5.22.0 単体の計測値です。

| 問題集 | GPU あり | GPU なし |
| --- | ---: | ---: |
| AJIMEE-Bench v2（628問） | **86.8%** | 85.8% |
| MCK-Bench（400組） | **86.5%** | 77.5% |
| 文化庁「異字同訓」の用例（200問） | **86.5%** | 84.5% |
| KanaKanji-HardBench（400問） | 76.5% | 62.8% |

短い同音語を前の言葉から選び分ける問題にはまだ誤変換が残り、次の課題です。

<details>
<summary>測った条件</summary>
<br>

- Asteria 5.22.0 を、開発者が GPU（RTX 3060）のある PC で測りました（GPU なしは同じ PC で GPU を無効化）。2027年1月1日測定。
- 前の文を渡し、文を打ち終えて 0.7 秒待ってから Space を押した、最初の変換です。
- AJIMEE-Bench v2 は、628問のうち 498問を Asteria の調整に使っています。残りの 130問では、GPU ありが 78.5%、GPU なしが 75.4% でした。ほかの 3 つは、調整に使っていません。
- MCK-Bench は、同じ読みの言葉を使う文を組にして、組の全部が正しかったときだけ正解に数えます。

[測定条件と結果（公式サイト）](https://asteria.stemstudio.dev/status#homophones)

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

<p align="center"><sub>
  <a href="https://aruiki.github.io/kanai/asteria-v3-promo.mp4?v=20261111">▶ 実際の画面の録画（Word で 107 文字を Space 1 回で変換）</a>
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

## 対応 OS・開発状況

| OS | 状況 |
| --- | --- |
| Windows 10 / 11（64bit） | 公開中 |
| macOS（Apple シリコン） | ベータ準備中（[#517](https://github.com/aruiki/Asteria-Japanese-IME/issues/517)） |
| Linux（Fcitx5 / IBus 等） | 未着手・コントリビューター歓迎（[#570](https://github.com/aruiki/Asteria-Japanese-IME/issues/570)） |

<sub>Linux 版は `crates/asteria-engine` / `crates/asteria-engine-ffi` をそのまま利用できる想定です。実装・調査の重複を防ぐため、始める前に [#570](https://github.com/aruiki/Asteria-Japanese-IME/issues/570) へご連絡ください。</sub>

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
| 打った文章 | 外へ送りません。変換のために覚えた分だけを、この PC に残します |
| 学習した言葉 | この PC に、暗号化して保存します。選び直した言葉や文と、その手がかりになる前後の言葉も入ります。設定の「学習・辞書」から、いつでも消せます |
| プライベート ウィンドウ | ブラウザーのプライベート ウィンドウで打った言葉は、覚えません |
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

<p align="center"><sub>実際の画面の録画の音楽: 「流るる時」（YouTube オーディオライブラリ）、打鍵音: NCPRIME（Pixabay）。</sub></p>
