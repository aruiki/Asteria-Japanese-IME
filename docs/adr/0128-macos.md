# 0128. Mac 版は、Mozc の Mac の入力部に、Windows 版と同じエンジンと AI を載せる

- 状態: 採用(2027-01-01)
- 関係: SPEC 10.2、REQ-4-3、REQ-10-8、REQ-10-9、[ADR 0012](0012-mozc-base.md)、[ADR 0067](0067-ai-first-candidate-publication.md)、
  [ADR 0093](0093-mozc-shell-rust-engine.md)、[測った記録](../verification/macos-engine-20270101.md)、[カード 111](../tasks/111-macos.md)

## 背景

Mac 版は、SPEC 10.2 に Swift で一から書く案があるだけだった。Windows 版の変換の良さは、Mozc・Rust の選び直しのエンジン・2 つの AI の組み合わせから来ている。
Mozc には Mac の入力部(InputMethodKit)、候補の窓、pkg を作る手順がすでにある。

## 決めたこと

- **Mozc の Mac の入力部を使う。** 変換サーバー・Rust のエンジン・AI のモデルは Windows 版と同じものを使い、Mac だけの変換の手順は作らない。
- **対象は Apple シリコンの macOS 13 以降。** AI は Metal で動かす。
- **llama.cpp は、Windows 版と同じく実行時に読む。** Metal の入った `libllama.dylib`・`libggml*.dylib` を 1 組だけ作り(`mozc/tools/mac/build_llama.sh`)、
  変換サーバーと Rust のエンジンが同じものを読む。GPU の選び方、同じ AI を 2 回載せない仕組み、AI がなくても打てることを、そのまま使える。
  llama.cpp は Metal の機器を専用 GPU として数えるので、「専用 GPU、3 GiB 以上」の決まりも変えない。
- **Mozc への変更は `mozc/patches/mac/` に分ける。** Windows のビルドは `mozc/patches/*.patch` だけを当てるので、Mac の変更で Windows 版の Mozc のソースは変わらない。
- **名前は Asteria、ID は `dev.stemstudio.inputmethod.Asteria`。** 本家の Mozc や Google 日本語入力と並べて入れられる。Windows 版にある旧名(Kotori)の引き継ぎは、
  Mac には前の版がないので要らない。
- **mitsume(GPU のない PC の変換)は入れない。** Apple シリコンの Mac には必ず GPU がある。ただし、英単語の出やすさの表(`english.dat`)だけは同梱する。
  日本語に混ぜて打った英単語を見分けるために、GPU のある PC でもエンジンが使う([ADR 0102](0102-english-words-as-readings.md))。
- **確定を待つ間に利用者が移ったら、AI を待たずに確定する。** Mac の入力部は全部のアプリで 1 つなので、待つ間は、移った先のアプリのキーも最長 3 秒止まる(Windows 版で止まるのは、そのアプリだけ)。
  前面のアプリかマウスのボタンが変わったら待つのをやめ、AI なしの変換で確定する。入力欄を離れるとき(`deactivateServer`・`commitComposition`)は、もう Enter を押した文だけを、離れる欄に確定する。
  ADR 0067 の「即時確定の要求では、表示中の読みを返す」とは、Enter を押した後だけ違う。Space と Enter を押した人は変換を選んでいるので、ひらがなで入ると直す手間が増える。Enter を押す前は 0067 のまま。
- **AI のモデルは、アプリとは別の部品にして、アプリの外(`/Library/Application Support/Asteria/Models`)に置く。** pkg の 9 割以上はモデルで、更新ではほとんど変わらない。
  アプリだけの更新用の pkg(`Asteria-update.pkg`)は、入っているモデルがその版のものと同じとき(SHA-256)だけ入る。違えば、何も変えずに止める。
  アプリの中に置くと、モデルもアプリの署名の対象になり、分けられない。
- **インストーラーは、本体ではなく「ひらがな」の入力ソースを追加する。** macOS 27 は、本体だけを追加しても入力メニューに何も出さない。追加の前に「システム設定」で利用者の許可を求めるので、許可の手順と、自分で追加する手順を画面に書く。
- **削除しても、macOS の入力ソースの記録は消さない。** macOS 27 が「フルディスクアクセス」で守っているので、そのためだけに広い許可は求めない。記録が残っていても、入れ直してログインし直せば使える。
- **見た目は、Windows 版に合わせず、macOS の標準に合わせる。** 基準は Apple の Human Interface Guidelines。色は意味の名前の色だけを使い、明暗・アクセントカラー・
  「透明度を下げる」「コントラストを上げる」に従う。候補の窓は、macOS 26 以降は Liquid Glass(NSGlassEffectView)、
  前の版はメニューと同じ半透明の素材(NSVisualEffectView)にし、選択はアクセントカラーにする。ロゴと枠は置かない。入力メニューの印は、並んで出る macOS のものと同じ大きさ(22 x 16)にする。
  動きは付けない(打つ速さを落とさないため)。
- **設定画面は SwiftUI で作る。** ページの分け方・項目・文言は Windows 版([ADR 0084](0084-web-settings.md)、[ADR 0099](0099-settings-five-pages.md))と同じにし、読み書きも同じ
  `KotoriSettingsBridge` を通す。Windows で項目が増えたのに、Mac で出すか出さないかを決めていなければ、`settings_service_test` が落ちる。
  辞書ツール・単語登録・キーの割り当てなどは Mozc の Qt の窓のままで、Qt の macOS のスタイルに従わせる。

## 選ばなかったこと

- **Windows 版の HTML の設定画面を、Mac の表示部品(WKWebView)で開く。** 直しは 1 か所で済むが、標準の部品でないので、スイッチ・選択・文字・読み上げが macOS と違ってしまう。
- **macOS 26 以降でも、候補の窓を前からの半透明の素材のままにする。** 初めは、後ろの字が透けて番号や説明の小さな字が読みにくくなると考え、こちらにしていた。文章の上に並べて出すと、
  後ろの字は強くぼけて、明るい配色でも暗い配色でも読めた(2027-01-01)。ほかの入力方式とも見た目が分かれるので、Liquid Glass に替えた。
- **Swift で入力部を一から書く(SPEC の前の案)。** 確定・再変換・アプリごとのくせの扱いを、Mozc が長く直してきた分から作り直すことになる。Rust の TIP で同じことをして、
  不具合が続いたのでやめた(ADR 0093)。
- **llama.cpp を静的につなぐ。** 変換サーバーとエンジンの両方に入り、Metal の部品がプロセスに 2 つできる。
- **MLX で動かす。** genmai の作者の IME は MLX を使っているが、モデルの形式と採点の手順が Windows 版と分かれ、精度を別々に確かめることになる。

## 残ること

- **M6(32 GB)のほかの Mac では、まだ確かめていない。** Metal は専用 GPU として数えられるので、Mac は高精度の AI で始まる。M1 や、メモリが 8 GB の Mac で重くないかは分からない。
- **内蔵 GPU の扱いが、Windows 版と分かれる。** Windows の次の版では、使える GPU が内蔵だけの PC は、軽い AI(CPU)で始めるように変わる。内蔵 GPU で正解率が大きく下がった記録が
  あったため([ADR 0127](0127-integrated-gpu-starts-light.md))。Mac に軽い AI(mitsume の変換のモデル)を入れない判断は、このまま変えない。
