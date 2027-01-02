# 0137. 設定画面の表示部品(WebView2)には、通信をさせない

- 状態: 採用
- 日付: 2027-01-02
- 関係: #541、[0084](0084-web-settings.md)(設定画面を WebView2 で出す)、[0105](0105-notify-only-updates.md)

## 背景

設定画面は、Asteria の中にあるファイルだけを、Windows に入っている表示部品(WebView2)で出している。画面の側から外へは何も取りに行かない
(`default-src 'none'`)。ところが部品そのものが、開いている間に Microsoft のサーバーへつなぐ。開いた場所が安全かを確かめる SmartScreen と、
Edge の更新や設定の確認で、入力した文字を送るものではない。それでも、「通信するのは、インストールと、新しい版の確認だけ」という Asteria の説明と合わない。

## 決めたこと

1. 部品を始めるときに、裏の通信(実験の設定など)、部品の更新、代わりの経路(プロキシ)を探すことを止める
   (`--disable-background-networking --disable-component-update --no-proxy-server`)。指定を渡すクラスは自分で書く
   (`kotori_web_settings.cc` の `WebViewOptions`)。SDK のものは clang では組み立てられない。
2. 落ちたときの記録を Microsoft へ送らない(`IsCustomCrashReportingEnabled`)。開いた所を SmartScreen に問い合わせない
   (`IsReputationCheckingRequired`)。
3. 画面の名前を `settings.asteria.localhost` にする。`.localhost` は、いつもその PC を指すと決まっている(RFC 6761)。前の `.invalid` は、
   部品が DNS サーバーに問い合わせることがあった。画面の中身は部品の中で渡すので、今までどおりサーバーは動かさない。
4. 部品が自分の状態を覚えるファイル(`webview2\EBWebView\Local State`)を、開く前に消す。残っていると、2 回目から Microsoft の
   サーバーへ 1 つつなぐ。画面が覚えること(前に見ていたページ)は別のファイルにあるので、そのまま残る。

データを全部消しても通信はなくなるが、遅い PC では開くのに数秒よけいにかかる。
名前を 1 つも引けなくする指定(`--host-resolver-rules`)も試した。1〜4 で通信がなくなり、ふつうのアプリが使わない指定なので、使わない。

## 影響

- 部品の更新は、今までどおり Windows が行う。Asteria の設定画面が止めるのは、自分が開いた部品の通信だけ。
- 「応援する」「ダウンロード」などのリンクは、今までどおりふだんのブラウザーで開く。
