# 現在の引き継ぎ(2027-01-01、公開版は v5.22.0)

**次にやること**:
- **v5.24.0 を出す前の確認**は [記録](verification/release-v5240-20270102.md)。公開したら、公開した版の確認を足し、この一覧から「v5.24.0 で出す」を外す。
- **打ち始めに、前の文に合う言葉を 3 つまで出すようにした**(#561、[ADR 0146](adr/0146-words-at-the-start.md)、[記録](verification/words-at-the-start-20270102.md))。
  既定はオン(利用者の決定)。読みが 4 文字までの間だけで、続きの文は作らない。点の付け方は `crates/asteria-engine/src/predict.rs`、窓は `engine/asteria_word_predictor.cc`。v5.24.0 で出す。
- **言葉を 1 つだけ打ったとき、ふだん書くほうを先に出すようにした**([ADR 0147](adr/0147-one-word-alone.md)、[記録](verification/one-word-20270102.md))。前に文があるときは触らない。
  表は `training/lexicon/build_usual_words.py` が作る。4 文字以下の言葉も、同じものを 2 回続けて選べば覚える(`rewriter/kotori_context_history.cc`)。v5.24.0 で出す。
- **ひっかけ文と、続く言葉で決まる同音語を、辞書で直すようにした**(#504、[ADR 0142](adr/0142-sayings-dictionary.md)、[記録](verification/sayings-20270102.md))。一覧は
  `crates/asteria-engine/src/sayings.txt`。「庭には二羽鶏がいる」「李も桃も桃のうち」「木の箸を折る」が出る。足すときは `training/sayings/README.md` の順に確かめる。v5.24.0 で出す。
- **設定に「変換ウィンドウ」のページを足し、候補番号を出すようにした**(#547、[ADR 0143](adr/0143-candidate-window-look.md)、[記録](verification/candidate-window-look-20270102.md))。
  設定の言葉も、名詞とカタカナ語でそろえた。新しい項目を足すときは、この調子に合わせ、例は `settings.js` の `HELP`(「？」)に書く。名前を変えるときは `was` に前の名前を残す。v5.24.0 で出す。
- **MultiType を、かな入力でも使えるようにした**(#504、[ADR 0141](adr/0141-multitype-with-kana-input.md)、[記録](verification/multitype-kana-20270102.md))。
  見分けは `crates/asteria-switchless/src/kana.rs`。かな入力で打った英単語は変換の AI が読まないので、英語の所を英字のまま残して変換する。v5.24.0 で出す。
- **候補・札・更新のお知らせ・インストーラーの窓を、設定画面と同じ見た目と短い言葉にそろえた**([ADR 0140](adr/0140-apple-like-windows.md)、
  [記録](verification/apple-like-windows-20270102.md))。窓には「出ました」「直しました」のような文を書かない。お知らせの `--change` も「〜を修正」のように短く書く。
  著作権の表示とリンクは `stemstudio.dev`。発行元の名前(`Manufacturer`、winget)は `stemstudio.jp` のまま。変えるときは、上書きの導入と winget での見分けを確かめる。
  v5.24.0 を出すとき、README と公式サイトの絵を撮り直し、本物の画面で角の丸みとインストーラーを見る。
- **前に入力した文を、途中で切らずに全部出すようにした**(#503、[記録](verification/candidate-list-20270102.md))。「。」で終わる文を、それを除いて
  覚える(`user_history_predictor.cc`)。CI で動かない `user_history_predictor_test` は、手元で `--test_tag_filters=` を付けて動かす。
- **設定画面の表示部品(WebView2)が Microsoft のサーバーにつなぐのを止めた**(#541、[ADR 0137](adr/0137-settings-window-without-network.md)、
  [記録](verification/settings-no-network-20270102.md))。つないでいたのは SmartScreen と Edge の更新の確認で、入力した文字は送っていない。v5.24.0 で出す。
- **ライブ変換が替わるまでの時間を選べるようにし、年から曜日までの日付の候補を足した**(#535・#536、[ADR 0136](adr/0136-live-conversion-delay.md)、
  [記録](verification/live-delay-and-dates-20270102.md))。短いかなは、ライブ変換ではひらがなのまま出す。v5.24.0 で出す。
- **新しい版のお知らせを、変更点の入った Asteria の窓に変えた**([ADR 0134](adr/0134-update-window-with-changes.md)、[記録](verification/update-window-20270102.md))。
  設定画面を開いたときと、サインインの 2 分後(版ごとに 1 回、全画面のアプリが前にあれば出さない)に知らせる。公開するときは
  `sign_update.py make … --change "変更点"` を 3 つまで付ける。窓は `mozc_tool.exe --mode=update_notice`。
- **AI を動かす GPU を設定で選べるようにした**(#506、[ADR 0133](adr/0133-choose-the-gpu.md)、[記録](verification/choose-gpu-20270102.md))。使える専用 GPU が 2 つ以上ある PC だけに出る。
  名前で覚え、なくなったら自動に戻る。GPU が 2 枚ある本物の PC では試していない。v5.24.0 で出す。
- **設定「前に入力した文を先に出す」を足し、外来語の一覧のいらない候補を減らした**([503 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/503)・
  [528 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/528)、[ADR 0131](adr/0131-past-inputs-while-typing.md)、[記録](verification/candidate-list-20270102.md))。
  オンにすると、1 文字目から、前に確定した文が変換の結果の上に出る(既定はオフ)。「ＬＯＶＥアンドピース」「栗エイト」のような候補は出さない。v5.24.0 で出す。
- **1 つの文の 2〜3 か所の打ち間違いも直すようにした**(#504、[ADR 0138](adr/0138-several-typos-in-one-sentence.md)、
  [記録](verification/several-typos-20270102.md))。1 か所ずつの直し方を場所ごとに集めて組み合わせる(`typo.rs` の `several_fixes`)。v5.24.0 で出す。
- **winget に載せる情報を作れるようにした**(#509、[ADR 0139](adr/0139-winget.md)、`mozc/tools/winget.py`)。v5.22.0 で作ったものは `winget validate` を通る。
  microsoft/winget-pkgs への提出は、メンテナが認めてから。
- **決まり文句は、2〜3 か所の打ち間違いも直すようにした**([516 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/516)、[ADR 0132](adr/0132-typos-in-set-phrases.md)、
  [記録](verification/set-phrase-typos-20270102.md))。自分たちで書いた 263 句の一覧に近い打ち方だけを見る。v5.24.0 で出す。
- **入力中の窓の 1 番目を、いつも Space で出る文にし、カタカナ語の英語を 2 番目から出すようにした**([481 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/481)・
  [482 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/482)、[ADR 0122](adr/0122-first-row-is-the-answer.md)、[記録](verification/first-row-and-english-20261231.md))。
  窓は、手が止まって答えが決まったときだけ出す(利用者の選択、1/1)。手が止まった後も Space の後も、0.6 秒たっても決まらなければ「思考中...」と出す。
  子音で手が止まると(`nihon` の n)、窓だけ「二歩」のような違う文になる不具合も直した。文の途中で止まって比べると、違う文は 80 回中 34 回から 0 回になった。
  遅い PC では、裏の先回りの変換を 1.5 秒で打ち切らないようにした。Space の後に 1 秒以上固まることと、窓と違う文が出ることがなくなった。
  Space の 1 番目の文は変えていない。v5.22.0 で出す。
- **入力中の窓から続きの予測をなくし、Tab を押したときだけ、ほかの候補と続きの文を作るようにした**([485 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/485)、
  [ADR 0123](adr/0123-tab-makes-answers.md)、[記録](verification/tab-makes-answers-20270101.md))。作っている間は「生成中...」と出す。上の件と同じ PR 484。見た目は利用者が 1/1 に見た。v5.22.0 で出す。
  Space で出る文は、窓でもう見たなら一覧の 1 ページ目の最後、窓が出る前に Tab を押したなら先頭に置く。打ち間違いのある文・数字・英単語・カタカナ語の一覧も、崩れないようにした。
  長さの上限で切れた続きの文は、言葉の切れ目まで戻す。
  README の設定画面の絵も、新しい「打っている間」「Tab キー」に替えた。
- **確定した後にアプリが数秒固まるのを直した**(v5.21.0 でも起きる。GitHub の Windows のメモ帳で 300〜700 回に 1 回。[ADR 0124](adr/0124-keys-do-not-wait-for-the-disk.md)、
  [記録](verification/keys-do-not-wait-20270101.md))。変換サーバーが、使った回数などをファイルに書き終わるまで、アプリに返事をしなかったため。裏で書くようにした。書き込みを 8 秒止めると、
  前は確定の返事が 8 秒遅れ、今は遅れない。
- **小文字で打った英単語が全部大文字になるのを直した**([488 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/488)、[記録](verification/english-word-case-20270101.md))。「このMENUは」→「このmenuは」。
  ふつうの英単語 243 文で、GPU ありは 102 → 214、GPU なしは 106 → 219。悪くなった文はない。
- **AI のファイルを読み込めないとき、ホームにファイルの名前と直し方を出すようにした**([489 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/489)、[記録](verification/home-ai-status-20270101.md))。読み終えるまでは「準備しています」と出す。
- **変換を待つ間に続けて押したキーが、消えたり順番が変わったりするのを直した**([490 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/490)、[ADR 0067](adr/0067-ai-first-candidate-publication.md)、
  [記録](verification/keys-while-waiting-20270101.md))。1.5 秒待っても AI の答えが出ないと、次に押したキーが消えていた。今は 3 秒待って、AI なしの変換で確定し、キーをアプリに渡す。
  Space を 2 回 → Enter を 2 回のとき、1 番目の候補で確定していたのも直した。
- **書き終えた文章を選んで変換キーを押すと、言葉の間違いを 1 文ずつ直せる**(REQ-9-18、[ADR 0110](adr/0110-proofread-written-text.md)、
  [確かめた記録](verification/proofread-written-text-20261227.md))。文の場所を覚えて次の文へ移るのは `src/win32/tip/asteria_proofread.cc`、文に切って間違いを
  探すのは `src/rewriter/asteria_proofread.cc`、1 文を開くのは `src/engine/engine_converter.cc` の `AsteriaOpenMistakes`。終わりの札は、入力モードの印と同じ窓に
  出す(`IndicatorInfo.asteria_message`、絵は `src/renderer/win32/asteria_message_image.cc`)。アプリごとのくせ(Chromium・古い入力欄・WPF)は ADR の「はまったこと」にある。
  **ブラウザーでは、選んだ所の全体を 1 つの変換中の文として開く**(`asteria_proofread.cc` の `TakeWhole`)。1 文だけを変換中にすると、Discord や Teams のような
  ページで、残りの文が消える。まねた欄はアプリの表の `edge_model`。
- **校正のとき、変換の間違い(「機能は雨だった」→昨日)も AI が見つける**(REQ-9-19、[ADR 0111](adr/0111-ai-finds-miswritten-words.md)、
  [測った記録](verification/miswritten-words-20261227.md))。正しい文への余計な指摘は 10,427 文のうち 5 件。見つかるのは、ありそうな間違いの 4 つに 1 つから 3 つに 1 つ。
  語ごとに同じ読みの別の語へ替えた文を作って、2 つの AI に比べさせるのは `crates/asteria-engine/src/proofread.rs`、裏で順に調べるのは
  `src/engine/asteria_miswritten_finder.cc`、続きを開くのは `src/win32/tip/asteria_proofread.cc`。GPU のない PC では動かない。
  打たない間に GPU のメモリを空けていたら(ADR 0117)、校正の側から AI を読み込み直して待つ(`crates/asteria-engine/src/worker.rs` の `Job::FindMiswritten`)。
- **WPF のアプリで、打つたびに候補の窓を消しては出し直していたのを直した**(同じ記録)。`src/win32/tip/tip_text_service.cc` の `OnLayoutChange` が、打ち込む先でない
  入力欄の知らせを使わない。
- **古い入力欄(EDIT)で、選び直しや校正の途中でほかの所をクリックすると、その後の Enter で、変換中の文がクリックした所にもう 1 つ入っていたのを直した**
  (同じ記録)。窓に字を尋ねたり、窓の字を書き換えたりするのは `src/win32/tip/asteria_window_text.cc`、選ばれている所を見張るのは `asteria_proofread.cc` の
  `OnWatchTimer`。
- **ブラウザーで、打っている途中でカーソルを左へ戻してから別の窓へ移ると、カーソルより後ろの字が消えていたのを直した**(同じ記録。公開している版にもある)。
  Chromium は、変換が外から終わると、カーソルのある所までしか残さない。`src/win32/tip/tip_edit_session_impl.cc` の `AsteriaKeepAllText`。
- **昔の作り(ANSI)のアプリの入力欄で、文字を選んで変換キーを押しても何も起きなかったのを直した**(同じ記録)。VB6 や古い Delphi の業務用アプリの EDIT は、選んだ字を
  渡してこないので、窓に尋ねる。Shift_JIS で渡してくる入力欄の字は、Unicode に直して読む(`src/win32/base/imm_reconvert_string.cc`)。
  場所や長さは、窓と同じ作りの頼み方で尋ねる(`asteria_window_text.cc` の `Ask`)。違うと、ほかのソフトが窓の知らせを見張っているときに、選ぶ所が 2 倍になる。
- **Firefox の書式つきの欄(メールやチャットの入力欄など)で、全部を選んで変換キーを押しても選び直しが始まらなかったのを直した**(同じ記録)。文章の頭にある
  見えない改行を外す。`src/win32/tip/tip_surrounding_text.cc` の `SkipHiddenLineBreak`。
- **まだ直していない**: Firefox の、文章を自分で持つページ(Discord などをまねた欄)で、校正の一覧が一度出た後に消えたことが 1 回ある。同じ操作を 140 回くり返しても起きず、原因は確かめていない。
  文字の場所を答えない瞬間に当たったとみて、0.1 秒後に聞き直す直しを枝 `fix/list-comes-back` に書いた(効くかを確かめる方法がないので、まだ入れていない)。
- **まだ直していない**: 「くーばねてぃす」が、GPU のある PC で「Cooked」になる。AI が作った文の英字は、読みと合うかを見分けられない(`crates/asteria-engine/src/reading_match.rs`)。
- **AJIMEE-Bench v2 の外れを見て、書き方を直した**(利用者の最優先。[記録](verification/ajimee-v2-20270101.md)、[ADR 0125](adr/0125-numbers-in-digits.md))。GPU ありは 85.0% → 86.8%、GPU なしは 85.5% → 85.8%。
  助数詞の付く数を算用数字に、凄い → すごい、わかる → 分かる、「公開して公開した」→「公開して後悔した」など。利用者の希望は 90%。今の 2 つの AI の選び方を変えるだけでは 88.9% が上限。AI の学習で上げるしかないが、選ぶ役の追加学習は前に 2 回試して届いていない([数字](verification/judge-train-20261223.md))。同じやり方はくり返さない。
- **GPU のない PC の打ち間違い・時刻・数字を直した**([486 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/486)、[記録](verification/cpu-accuracy-20270101.md))。「明日の3時」が「朝の3時」、`1ji` が「1次」になるのも直した(後の方は GPU でも起きていた)。
- **かな入力の打ち間違いを、前の文も見て直すようにした**([497 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/497)、[ADR 0126](adr/0126-kana-input-typos.md)、[記録](verification/kana-input-typos-20270101.md))。
  Shift が遅れて「びょういん」が「びよういん」になる、など。打ち間違い 600 問で、GPU ありは 16 → 487、GPU なしは 17 → 477。「熱が出たので」の後なら病院、「髪を切りに」の後なら美容院になる。
  報告者に確かめてもらうのは、公開した後。
- **公開の投稿と試用の記事を読んで見つけた不具合を直した**([504 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/504)・[506 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/506)・
  [509 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/509)、[記録](verification/found-by-users-20270101.md))。「よろしくお願いします」が出ない、半角と全角の混ざった数字、二羽などの数え方、
  MultiType とライブ変換、英単語の一覧の崩れた候補、「Asteria」の綴り、かな入力で Shift が遅れた語の候補([497 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/497))、
  Tab で前に入力した文の全部が出ないこと([503 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/503))、インストーラーの進み具合と ARM。
  **内蔵 GPU だけの PC は、軽量(CPU)で始めるようにした**([ADR 0127](adr/0127-integrated-gpu-starts-light.md)。12/14 に利用者が決めた既定を変える。その PC で正解率が 18% まで下がった記録が公開されたため)。
  自分の issue は細かく分けず、この 3 つのジャンルの issue に足していく(利用者の希望。分けすぎると、ほかの人が書きにくくなる)。
- **文を見比べる AI の元のファイルが、取り寄せ先から消えた**(1/1 に確かめた。Hugging Face の `subdiox/genmai-310M` の、固定していた版 `143e574c…` が 404)。今の版は `4faabbb5329b66eeb527a4f475e82847fddbf584`。
  公開中のモデルの MSI と CI のキャッシュを使うので、v5.22.0 の公開には響かない。`training/genmai/` の版を替えるとキャッシュの鍵が変わり、利用者に 1.5 GB を取り直させるおそれがあるので、
  同じ中身になることを確かめてから、後の版で直す。
- **MultiType は、初めはオフのまま**にする。[結果](verification/multitype-20261230.md)を見て、利用者が 12/30 に決めた。次の版でも変えない。
- **v5.22.0 の知らせを、全部の PC に広げる。** 2027-01-01 に 10 台に 1 台で始めた([記録](verification/release-v5220-20270101.md))。1 日たって不具合の報告がなければ、利用者に聞いてから、
  `python -X utf8 mozc/tools/sign_update.py make v5.22.0 --percent 100 --msi <確かめた Asteria64.msi> --out notice.txt` で作り、`publish` で出す。困ったことがあれば `stop`。
  **`update.txt` は二度と置かない。** v5.13.0〜v5.15.0 の更新役が読んで、画面なしに入れてしまう。
- [425 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/425)(カスペルスキーが v5.13.0 の更新役を「トロイの木馬」とした)は、12/30 に閉じた
  (利用者の指示。疑われた自動更新は v5.16.0 でなくし、その後の報告がない)。なぜ疑われたかと、今の版がどう判定されるかは確かめていない。コード署名は、申し込みが利用者の名前でしかできないので、まだ何もしていない。
- [452 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/452)(折り返した文に候補の窓が重なる)を直した。10 種類の入力欄で確かめた
  ([記録](verification/candidate-below-wrapped-text-20261229.md))。v5.18.2 で出した。**Word ではまだ重なる**と、12/30 に報告者から知らせがあった。Word と Outlook の本文にだけ効く直しを
  v5.21.0 で出し、**Space の後の窓は Word でも直った**と、1/1 に返事が来た。打っている間の窓だけが上下に飛ぶ。Word の答える場所が文書の枠の分だけずれるとみて直した。次の版で出したら、
  もう一度見てもらう。Word がないので、こちらでは確かめられない。直ったと返事が来たら閉じる。
- **選んでいる文節の目印を、青い線と薄い青の背景にした**([394 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/394)の後の要望、[ADR 0118](adr/0118-focus-mark.md)、
  [記録](verification/focus-mark-20261230.md))。Chrome・Edge・WPF は背景を使わないので、線だけになる。v5.21.0 で出した。
- [459 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/459)(二重敬語の直し方が崩れる)は v5.19.0 で直し、報告者が 84 文すべてで直ったと確かめたので、12/30 に閉じた。
- **設定画面を Apple 風に作り直した**([ADR 0116](adr/0116-settings-with-evidence.md)、[記録](verification/settings-redesign-20261230.md))。要素ごとに要る・要らないを根拠で決め、虹色と動きを絞って入れた。
  利用者が見た目を見て、12/30 に取り込み([PR 468](https://github.com/aruiki/Asteria-Japanese-IME/pull/468))、v5.20.0 で公開した。
  README の設定画面の絵(`docs/images/readme/`)も、利用者に見せてから新しい画面に替えた。
- **打たない間に GPU のメモリを空けるスイッチを付けた**([463 番](https://github.com/aruiki/Asteria-Japanese-IME/issues/463)、[ADR 0117](adr/0117-release-idle-gpu.md)、
  [記録](verification/release-idle-gpu-20261230.md))。設定の「変換」の「AI」の下。初めはオフで、専用 GPU のある PC にだけ出る。見た目は利用者が 12/30 に見て決めた。アプリの表も試した(VS Code の 3 項目が 1 度だけ外れたが、打ち直しでは再現しない)。v5.21.0 で出した。
  エンジンの側は Rukoto さんの [PR 470](https://github.com/aruiki/Asteria-Japanese-IME/pull/470)(12/30 に取り込んだ。AGPL-3.0 以外での配布・利用も、PR の中で承諾をもらっている)。
  463 番は、スイッチの入った版を公開してから、報告者に知らせる。
- **AI を「高精度(GPU)」と「軽量(CPU)」から選べるようにした**([ADR 0119](adr/0119-ai-model-choice.md)、[記録](verification/ai-model-choice-20261231.md))。「内蔵 GPU で AI を動かす」はなくした。
  「入力中の予測を出す」も足した。どの PC にも同じ欄を出す(利用者の指示)。v5.21.0 で出した。内蔵 GPU だけの PC での速さは測っていない。
- **オン・オフの切り替え・オンにする・オフにする・変換し直すに、好きなキーを割り当てられるようにした**([ADR 0121](adr/0121-assign-keys.md)、[記録](verification/assign-keys-20261231.md))。
  CapsLock も使える。設定の「入力」の「キー」。キー割り当ての表は書き換えず、`asteria_key_bindings` を上に重ねる。v5.21.0 で出した。
- **MultiType の設定を「変換」へ移し、「打ち始め」を足した**([ADR 0120](adr/0120-multitype-starts-in-letters.md)、[記録](verification/multitype-letters-first-20261231.md))。はじめは「ローマ字」。v5.21.0 で出した。
- **同じ読みの名詞が続く文(貴社の記者が汽車で帰社した)を、違う言葉で変換するようにした**([記録](verification/same-reading-run-20261231.md)、`crates/asteria-engine/src/same_run.rs`)。
  2 つだけの並び(貴社の記者が)は直さない。v5.21.0 で出した。
- 公開と main のビルドが、辞書の元のファイルを配る GitHub の混雑(503)で、始めてすぐ失敗することがある(12/25〜27 に 5 回)。間を空けてやり直すようにした
  ([PR 433](https://github.com/aruiki/Asteria-Japanese-IME/pull/433)、`mozc/tools/retry_open.py`)。それでも落ちたら、実行をやり直せば通る。

ふだんの公開は週 1 回にまとめる(利用者、2026-12-22。入力できないなどの重い不具合だけすぐ出す)。
利用者の PC に試しの版を入れない。キーやマウスを送る道具は、GitHub の使い捨ての Windows か Sandbox の中だけで動かす。

公開の前にすること: `mozc/tools/ab_suite.py` で判定用の組を 1 回だけ流して前の版と比べる(どちらの版も `setup_mozc_tree.ps1 -Snapshot` で
作り直す。12/24 までにこの道具で保存した版には、製品の名前の辞書が入っていない)→ 最後の MSI でアプリの表(「App matrix」。Chrome で打っている間の更新も、同じ実行の中で 16 台で試す)→
Sandbox で前の版からの更新 → 公開の文は、その版で変わったことだけを書き、前の版の節は `docs/CHANGELOG.md` へ移す(#389)。

**v5.18.2(2026-12-30)**: 確かめた結果は [release-v5182](verification/release-v5182-20261230.md)。
- **折り返した文に候補の窓が重ならないようにした**(#452、REQ-10-7、[記録](verification/candidate-below-wrapped-text-20261229.md))。先頭の行から最後の行までを、
  避ける場所として渡す(`src/win32/tip/tip_ui_handler_conventional.cc` の `AsteriaCoverTextLines`)。
- **応援のお願いを、Windows の通知から、画面の右下に自分で描く窓に変えた**([ADR 0113](adr/0113-recap-window.md)、[記録](verification/recap-window-20261229.md))。
  「応援する」は `https://stemstudio.dev/asteria/support?from=app` だけを開く(`src/gui/tool/kotori_support_window.cc`・`kotori_support_reminder.cc`)。
- **打ち間違いの補正を切る設定をなくし、いつも補正する**(利用者の判断、[ADR 0114](adr/0114-always-fix-typos.md))。前の版でオフにして保存した設定も読まない。
  README の設定画面の絵は、なくしたスイッチのない v5.18.2 の画面に替えた(絵の元と作り方は `docs/images/readme/`)。

**v5.22.0(2027-01-01)**: 確かめた結果は [release-v5220](verification/release-v5220-20270101.md)。上の「v5.22.0 で出す」と、校正・AJIMEE-Bench v2・かな入力・固まりの項目がこの版。

**v5.21.0(2026-12-31)**: 確かめた結果は [release-v5210](verification/release-v5210-20261231.md)。
- 好きなキーの割り当て(REQ-11-8、[ADR 0121](adr/0121-assign-keys.md))、AI モデルの選択([ADR 0119](adr/0119-ai-model-choice.md))、入力中の予測のスイッチ、
  MultiType の打ち始め(REQ-9-14、[ADR 0120](adr/0120-multitype-starts-in-letters.md))、同じ読みの名詞が続く文の直し、文節の目印([ADR 0118](adr/0118-focus-mark.md))、
  Word と Outlook の候補の窓の直し(#452)、打たない間に GPU のメモリを空けるスイッチ([ADR 0117](adr/0117-release-idle-gpu.md))。
- お知らせの試験が「更新を確認」を押す場所は、専用 GPU のある PC に合わせた(「一般」に「メモリ」の欄が増えたため)。

**v5.20.0(2026-12-30)**: 確かめた結果は [release-v5200](verification/release-v5200-20261230.md)。
- **設定画面を Apple 風に作り直した**([ADR 0116](adr/0116-settings-with-evidence.md)、[記録](verification/settings-redesign-20261230.md))。変えたのは `src/gui/config_dialog/` の
  4 ファイルだけで、設定の項目・名前・保存の形は同じ。「その他」のページは「一般」になった。
- お知らせの試験(`mozc/tools/sandbox_update_notice_test.ps1`)が押す場所を、新しい設定画面に合わせた。

**v5.19.0(2026-12-30)**: 確かめた結果は [release-v5190](verification/release-v5190-20261230.md)。
- **MultiType を足した**(REQ-9-11〜9-13、[ADR 0115](adr/0115-multitype.md))。半角/全角を押さずに、日本語と英語を打てる。設定の「入力」でオンにする(初めはオフ)。
  見分けるのは `crates/asteria-switchless`(1 キーごとに、日本語の語と英単語の並びの点を比べる)。Mozc からは `src/engine/asteria_switchless.cc` が
  `asteria_engine.dll` を通して呼ぶ。コードを打っている所・コマンドの窓・パスワードの欄では、キーをアプリに渡す(`src/win32/tip/asteria_multi_type.cc`)。
  1 行を打って試す道具は `mozc/tools/switchless_type.py`、アプリの表は「App matrix」の `multitype`。
- **二重敬語の直し方が「たい」「ながら」などの前で崩れるのを直した**(#459、REQ-9-7、[記録](verification/double-honorific-forms-20261230.md))。「おっしゃられたい」を
  「おっしゃったい」にしていた。くださられる・見れよう・検討ささせて なども見つける。
- **更新の間に打っていたアプリが、20 秒ほど固まるのを直した**(REQ-4-2、[記録](verification/engine-start-wait-20261230.md))。起動したエンジンがもう動いていなければ、
  つながるのを 20 回待たずに 2 回でやめる(`src/client/server_launcher.cc`)。効くのは v5.19.0 の次の更新から。

**v5.18.1(2026-12-29)**: CI で作った MSI は 5.18.6685.100。下の 1 つだけを v5.18.0 に足した(利用者の判断、12/29)。確かめた結果は
[release-v5181](verification/release-v5181-20261229.md)。利用者の PC にはまだ入れていない。
- **更新の後に、開いていたアプリで候補の窓が出なくなるのを直す**(REQ-10-7、[ADR 0112](adr/0112-bring-back-candidate-window.md)、
  [確かめた記録](verification/candidate-window-restart-20261227.md))。元の Mozc の `src/renderer/renderer_client.cc` は、窓のプログラムを自分で 1 回起動したアプリでも、
  起動に 1 回失敗したアプリでも、二度と起動しなかった。今は 0.5〜5 秒おきに試し直す。セットアップ(`mozc/bundle/ui/Relaunch.cs`)も、入れ終わったら窓とエンジンを起動する。

**v5.18.0(2026-12-27)**: CI で作った MSI は 5.18.6679.100。確かめた結果は [release-v5180](verification/release-v5180-20261227.md)。利用者の PC に
入れた(12/27 22:59)。
- **「古い箸でラーメンを食べた。」が「古い橋で」になるのを直した**(#371 の追記、[記録](verification/homophone-tie-20261226.md))。10 字以上の文で、漢字の語だけが
  違うときは、ほぼ同点でも辞書へ戻さず AI の答えを使う(`rank.rs` の `KeepMargins::swap`)。
- **同じ文なら、どう打っても同じ答えになるようにした**(REQ-9-4、[ADR 0109](adr/0109-same-answer-however-typed.md)、
  [数字](verification/same-answer-20261226.md))。(1) 文の終わりの形で終わる読みは、「。」を付けたものとして AI に選ばせる(出す字には付けない。
  `crates/asteria-engine/src/closing.rs`)。「。」の有無で答えが変わる文は 2,067 文のうち 54 → 4 文。GPU のない PC(mitsume)は「。」があっても
  良くならないので、逆に外して変換する(39 → 0 文)。(2) 確定した字を選んで変換キーを押したときは、
  前の文と後ろの文を AI に渡し、**書いてある字を 1 番目、AI の答えをそのすぐ下**に置く(`src/engine/engine_converter.cc` の `AsteriaReconvert`・
  `AsteriaPutSourceTextFirst`、`src/win32/tip/tip_edit_session.cc` の `AsteriaSendConvertReverse`)。押しただけで字が変わることはない(ひらがなだけの文字と
  計算式は、変換したくて押すので、答えを先に出す)。
  打ち方をそろえて比べる道具は `mozc/tools/consistency_check.py`(13 通り)。
- **1 つの文に同じ読みの別の語が 2 つあるとき、どちらも同じ字にしない**(#371、[記録](verification/same-reading-twice-20261226.md))。
  「天候が悪く、転校の日は雨だった」が「天候の日は」になっていた。同じ読みの語の場所ごとに、切り出した所と文全体で LLM と変換用の AI の
  点の差を足し、9.0 以上のときだけ入れ替える(`crates/asteria-engine/src/repeat.rs`)。もっとよく使う語へ替えるときは、その分を引く
  (短く切り出すと、AI はよく使う語に寄る)。見つけるために、結果を見る前に「意地悪な文」を 684 文書いた(`eval/sets/nasty/`、採点は
  `mozc/tools/score_meaning.py`)。意味の違う字になった文は、調整用 430 文で 32 → 24 文、判定用
  254 文で 22 → 17 文(目標の半分には届いていない)。今までの問題集では差し引きゼロ(3 文直り、3 文を新しく外した)。
  同梱の手がかりの表は、同じ文の中では語から 4 字以内の手がかりだけを数えるようにした(離れた「書類」に引かれて「髪」が「紙」に
  なっていた)。前の文の手がかりは、離れていても数える。
- **言葉の間違いの正しい形を、打っている途中の窓と Tab の一覧にも出す**([記録](verification/mistakes-on-tab-20261227.md))。間違いのある一番上の行の
  すぐ下に、正しい形と理由を 1 つだけ足す。打ったとおりの行は動かさない(「自動で直す」の設定なら先頭)。
  `src/engine/engine_converter.cc` の `AsteriaOfferRightFormInRows`・`AsteriaTakeRightFormOutOfRows`。
- **言葉の間違いの表に、36 の形を足した**(「あっとゆうまに」「白羽の矢があたった」「お願いたします」など。[記録](verification/wording-check-20261224.md)の
  「足した言葉」)。人が書いた 92 万行で新しく 18 か所を見つけ、間違った知らせはない。

**v5.17.1(2026-12-26)**: CI で作った MSI は 5.17.6662.100。確かめた結果は [release-v5171](verification/release-v5171-20261226.md)。利用者の PC には
まだ入れていない。
- **更新の後に、開いていたアプリで打てなくなるのを直した**(REQ-4-2、[確かめた記録](verification/engine-restart-20261226.md))。更新の間にエンジンの起動が 1 回失敗すると、
  元の Mozc の `src/client/client.cc` はそのアプリで二度と試さなかった。今は 0.5〜5 秒おきに試し直す。Chrome で打ちながらの更新で打てなくなった台数は、
  v5.17.0 が 16 台中 15 台、v5.17.1 が 0 台。直しはアプリが読み込む部品の中にあるので、**v5.17.1 に上げるその 1 回は、打ち続けるとまだ起きる**(8 台中 3 台。
  打たずに待てば 8 台中 0 台)。12/25 に利用者の PC で起きた「エンジンが起動しない」も同じ原因とみるが、その場では確かめていない。
- **言葉の間違いの知らせを、黙って止めない**(REQ-9-9、[ADR 0108](adr/0108-never-stop-telling-mistakes.md))。2 回使われなかった種類を知らせなくする決まりをなくした。

**v5.17.0(2026-12-26)**: CI で作った MSI は 5.17.6659.100。確かめた結果は [release-v5170](verification/release-v5170-20261226.md)。利用者の PC に
入れた(12/26 9:45。変換エンジンは、次に使ったときに起動し、GPU で動いている)。
- **言葉の間違いがあれば、はじめの Space で候補の一覧を開く**(#394、REQ-9-7、[ADR 0107](adr/0107-open-list-for-mistakes.md)、
  [確かめた記録](verification/mistake-list-20261225.md))。一覧で色を付けるのは、正しい形の、直して変わった字だけ(橙の太字)。打ったとおりの候補と直した候補を上に
  まとめ、線で分ける。選んでいる行の虹色は、どの一覧でも薄くした(どれも利用者が選んだ)。開くのは `src/session/session.cc` の `AsteriaConvert` から、
  変わった字は `src/engine/asteria_mistake_notice.cc` の `AddChange`、描くのは `src/renderer/win32/candidate_window.cc` の `GetChangeMarkers`。見た目は `kotori_candidate_snapshot` で絵にして確かめられる。

**v5.16.0(2026-12-25)**: CI で作った MSI は 5.16.6657.100。確かめた結果は [release-v5160](verification/release-v5160-20261225.md)。利用者の PC には
12/25 17:29 に入れた(その直後に変換エンジンが起動しなくなり、再起動で直った。上の v5.17.1)。
- **言葉の間違いは、打っている途中のひらがなのうちに赤い点線で知らせ、もう一度の Space で直す**(#394、REQ-9-7、[ADR 0106](adr/0106-mistakes-while-typing.md)、
  [数字](verification/mistakes-while-typing-20261225.md))。すぐ下の細い窓と、Tab で直す操作はなくした。裏で済ませた変換の結果から見分けるので、AI の計算も
  待ちも増えない。読みの中の場所は `src/engine/asteria_mistake_notice.cc` の `AsteriaUnderlinesInReading`、打っている途中の線は
  `src/engine/engine_converter.cc` の `AsteriaCheckTyping`・`AsteriaMarkTyping`。VS Code・コンソール・書式つきの古い入力欄は、アプリが色を付けないので線が出ない。
- **更新は知らせるだけ**(REQ-12-4、[ADR 0105](adr/0105-notify-only-updates.md)、[試験](verification/update-notice-20261225.md))。Asteria は exe を受け取らず、
  入れず、SYSTEM の権限で動くものを残さない。新しい版があれば 1 回だけ通知し、「ダウンロード」でブラウザーが GitHub の `Asteria-Setup.exe` を直接受け取る。
  v5.13.0〜v5.15.0 の人には知らせられないので、一度は手で入れ直してもらう(公開の文と README に書いた)。

**v5.15.0(2026-12-25)**: CI で作った MSI は 5.15.6654.100。確かめた結果は [release-v5150](verification/release-v5150-20261225.md)。利用者の PC には
入れていない(「入れて」と言われてから)。
- **変換した後の Space は、間違っていそうな言葉から変える**(REQ-11-5・11-6、[ADR 0104](adr/0104-start-from-doubtful-words.md)、
  [数字](verification/doubtful-words-20261225.md)): 太い線を先頭の文節ではなく、次に変わる言葉に付け、Space は文全体を意味の通りそうな順に
  変える。窓には変わる言葉だけを並べる。← → で動いた後は、その言葉の候補。1 番目の変換と待ちは変えていない。設定は
  `asteria_doubtful_words_first`(**はじめからオン**。利用者が選んだ、2026-12-24)で、オフなら前と同じ動き。並べ方は
  `src/engine/asteria_sentence_walk.cc`、キーとのつなぎは `src/engine/engine_converter.cc` の `AsteriaShowSentence` のまわり。
  はじめからオンなので全員の動きが変わる。本物のアプリの表は、main の MSI(5.14.6652.100)ですべて ○(2026-12-25)。RichEdit だけ窓がずれていたのを
  直した(#422)。

**v5.14.0(2026-12-24)**: CI で作った MSI は 5.14.6647.100。確かめた結果は [release-v5140](verification/release-v5140-20261224.md)。利用者の PC には
入れていない(「入れて」と言われてから)。
- **「もしかして」から選んだ言葉を覚える**(REQ-8-5、[数字](verification/learn-chosen-correction-20261224.md)): 「ふせんです」で「伏線です」を
  選んで確定しても、学習は 1 番目だった「付箋」を覚えていて、「伏線を」に効かなかった。足す候補の自立語を、その候補の言葉にした(`src/rewriter/correction_rewriter.cc`)。
  選んだ後に助詞を変えて打つと、AI を使わない設定では 1 番目(358 語のうち 132 → 312)、AI を使うときは 2 番目に出る。ふつうの候補と同じ。
- **「もしかして」の一覧を、正しい文では自分から開かない**(REQ-11-4、[決まりと数字](verification/correction-window-20261224.md)): 「寒いですね」と正しく
  出たのに一覧が開いて「作務衣ですね」をすすめるのをやめた。1 番目がその読みの別の言葉として辞書にあれば開かず、候補は一覧に残す
  (`src/rewriter/correction_rewriter.cc`)。読みのまま残ったとき(すくつ)などは、前と同じく開く。
- **言葉の間違いの知らせ**(#394、[ADR 0103](adr/0103-point-out-mistakes.md)、[数字](verification/wording-check-20261224.md)): Space で変換した文の、
  ら抜き・さ入れ・二重敬語・書き間違い・言い回し・日付と曜日の食い違い・読み違い(ふいんき)に赤い点線を引き、すぐ下の細い窓に「正しい形・短い理由・
  TAB のキー」を出す。打った文は変えず、Tab で直し、Esc・BackSpace で戻る。どの種類も同じ動き。2 回続けて使われなかったものは出さない
  決まりは、v5.17.1 でやめた([ADR 0108](adr/0108-never-stop-telling-mistakes.md))。見分け(`src/rewriter/asteria_wording.cc`)は AI を使わない表と計算で、校正(カード 105)でもそのまま使う。
  人が書いた 46 万行で、間違った指摘は 1 万行に 0.04 件。設定は
  `asteria_mistake_action`(知らせる・自動で直す・何もしない。はじめは「知らせる」)。「自動で直す」は Space のときに直した文を出し、橙の点線を引く。
- **自動更新で v5.13.0 から上げる人は、AI のモデルの部品(1.5 GB)を受け取り直す。** 使い回すはずの部品が作り直されていた。この 1 回だけで、次の版からは
  v5.14.0 の部品を使い回す(#416)。
- **まだ直していないこと**: WebView2 のない PC で開く古い形の設定画面には「言葉の間違い」がない(待つ間に押したキーの件は v5.22.0 で直した)。

**v5.13.0(2026-12-24)**: CI で作った MSI は 5.13.6640.100。確かめた結果は [release-v5130](verification/release-v5130-20261224.md)。利用者の PC に
入っている(12/24 に確かめた)。

変換
- **打ち間違いの直し**([ADR 0101](adr/0101-typo-fix-by-engine.md)、[数字](verification/typo-fix-20261223.md)): どの PC でも、エンジンが AI で確かめて
  直す(GPU のある PC は文を見比べる AI、ない PC は mitsume で変換し直して点数を比べる)。今の文より 9 倍以上もっともらしいときだけ直すので、
  正しく打った文をほとんど書き換えない(GPU なしで、初めて使う 2,996 文のうち 2 文と 300 文のうち 1 文)。長い文と、かなの重ね・入れ替わり・濁点・「ゃゅょ」の
  抜けも直す。初めて使う打ち間違い 300 文で、直った文は GPU ありで 231 → 269、なしで 157 → 223(組は別)。GPU ありの短い文(24 文字まで)
  だけなら 183 → 178 で良くなっていない。測るときは、キーを 1 つずつ渡す `session_eval.py` を使う(`converter_main` では補正が動かない)。
- **日本語に混ぜて打った英単語**(#404、[ADR 0102](adr/0102-english-words-as-readings.md)、[数字](verification/english-words-20261224.md)): 文のどこでも、
  どの PC でも英語で出す。初めて使う 400 文で、すべて英語で出た文は GPU ありで 116 → 342、なしで 99 → 300。Mozc がキーの規則で補正した文
  (「んあ」→「んな」)があると文の全体に AI が使われていなかったのも、ここで直した(「konna」のように n 2 つで打つ人の文)。
- **書き方の好みを覚える**(#402、[ADR 0100](adr/0100-notation-style-memory.md)): 同じ書き方(「お茶を頂く」「すべて」など)を続けて選ぶと、
  ほかの文でも先に出す。#396 の残り半分。
- 「昨日買った**箸**で…**橋**を渡った」: 同じ読みの語が 1 文に 2 回出るとき、前後の同じ語を見せずに比べる(#371。#397 と、その基準の直し。
  [数字](verification/repeat-clause-20261223.md))。
- けがの「**治**る」と、文の頭の「**事**の次第」(#396、[数字](verification/kanji-by-meaning-20261223.md))。
- 文章の中の送り仮名は AI に任せる(#395、[数字](verification/notation-in-sentences-20261223.md))。
- 前の文がないとき、選ぶ役の AI の点が崩れるのを直した(#387、[数字](verification/judge-lead-20261223.md))。漢字の語だけが違う 2 文で
  重みを上げ直すのをやめた(#391)。
- **ここまでの変更で、人が書いたふつうの文の「意味の間違い」は減っていない**(見たことのない 1,200 文で v5.12.6 と比べて 43 → 44。
  完全一致は 856 → 869。[カード 101](tasks/101-homophone-and-everyday.md) の「最後の確認」)。増えたのは書き方の一致だけ。
- 名簿の異体字と JIS 第 3 水準の漢字(#390、報告 #388)、どの辞書にもない普段の語 54 組(#393)、数の化け(#377)。
- 選ぶ役の AI の追加学習は 2 回とも届かず、**やめた**([数字](verification/judge-train-20261223.md))。もう試さない。

入力とアプリ
- **続けて打ったキーが消える・順番が入れ替わる**のを直した(#379)。本物のアプリ 10 個に同じ操作をした表で、×だった操作が全部 ○。
  表の道具は `mozc/tools/app_matrix.py`(#378)で、Actions の「App matrix」から MSI の実行番号を渡して動かす。公開の前に必ず回す。
- **Chrome・Edge で、確定した直後の言葉がひらがなのまま入る**のを直した(#385)。ブラウザーが古い前の文を返すため。

軽さ
- **GPU のない PC の長い待ち**を減らした(#381、[数字](verification/cpu-waits-20261223.md))。珍しい書き方が 1 番目に出るのも減らした
  (でんしゃ → 田舎。#384、[数字](verification/cpu-short-20261223.md))。
- **同じ AI を GPU に 2 回載せる**のをやめた(#382)。GPU のメモリ −741 MB。エンジンの作りの見直し(#376)。

設定画面と配布
- 設定画面を 5 ページにまとめ、効いていない項目(プレゼンテーションモード、管理者の設定、使っていない履歴を消す、別々の配色、AI モデルの欄)と
  火花をなくした。スライダーの下の ☹ は、画面の倍率が 100% でないと画像が際限なく大きくなっていたのが原因(#398、
  [ADR 0099](adr/0099-settings-five-pages.md))。使わなくなった「追加の AI の受け取り」のコードも消した。
- **自動更新**([ADR 0098](adr/0098-auto-update.md)、[試験](verification/auto-update-20261224.md)): 小さな更新役(`asteria_updater.exe`)が 1 日 1 回
  GitHub を確かめ、PC を使っていない間に入れる。2026-12-25 に配るのを止め、知らせるだけの形に変えた(上の「次にやること」)。
- 中身の変わらない部品(AI のモデル・高速化・mitsume の MSI)は、前に公開したものをそのまま使い、更新のときに受け取り直さない(#392、
  `mozc/tools/parts.py`)。
- 公開ページの文は、その版で変わったことだけにした(#389)。

**v5.12.6(2026-12-22)**: Excel のセルごとの入力モードが戻らない件(#373)を直した。0xF3/0xF4 を利用者の切り替えとして
数えず、入力欄の中でアプリが決めたモードに逆らわない。入力モードはアプリごと(`asteria_share_input_mode`、既定オフ)。
1 番目がひらがなのときの Space は 1 番目のまま(`asteria_space_skips_reading_top`、既定オフ。v5.12.3 の動きをやめた)。
同じ読みの語が 1 文に何度も出るときの見直しを足した(#372、今は `repeat.rs`。`ASTERIA_ENGINE_REPEAT=0` で止まる)。
いずれも #374。CI の MSI(5.12.6613.100)を利用者の PC に入れた。
#373(本物の Excel)と #372 は、報告者が直ったことを確かめた(12/23)。残り: 同じ読みの見直しは、GPU が休んだ直後に mitsume が
答えたときは動かない。

**v5.12.5(2026-12-22)**: ひらがなのまま打った英単語を英語で出す(code・merge など。`crates/asteria-engine/src/english.rs`)。

**v5.12.4(2026-12-21)**: Google 日本語入力にあって欠けていたものを埋めた 1 回目(#365)。80 問の聞き取り
(`D:\Asteria\cache\scratch\gap\gap.json` の形、機能ページと Mozc に含まれない Google 社内データの一覧から)で洗い出した。
数字 4 桁を時刻・日付に(1638 → 16:38、Mozc の機能が一覧の最後にあった)、郵便番号の取り違えた候補を消した、
もしかしては文節全体の読みでも引き、1 番目が読みのままなら 2 番目に出す(読み違いを 47 語足した)、1 番目がカタカナ語なら
英語表記を 5 番目に、新NISA・推しの子・大阪・関西万博を `name_additions.tsv` に足した。同じ 56 問で 1 番目の正解 38 → 41、
最初の 9 件 47 → 55。数字・英字とそれに続けて打つ記号を半角の既定にした(#367、利用者の指示「全角はほとんど消えた」)。
保存済みの表は前の既定のまま(か空)なら一度だけ置き換え(`asteria_character_form_v2`)、覚えた形は `asteria_cform.db` に
移して一度捨てた。Mozc の試験は `ConfigHandler::SetMozcCharacterFormRules` で Mozc の表にして動かす(全角・半角の表は設定を
変えても自動では読み直されないので、試験の準備で `CharacterFormManager` を読み直す)。配色の既定を Windows に合わせ、
思考時間のつまみに光と火花(#364)。残り: 「ちいかわ」「ミャクミャク」が 7 番目(新語のコストを上げるかは大きい評価で決める)、
アプリごとの場面(パスワード欄・表計算・ゲームなど)の差。

**v5.12.3(2026-12-21)**: 1 番目が打った読みのまま(ひらがな)なら Space で 2 番目を選ぶ(#361、`asteria_skip_reading_top`、既定オン。
句読点の自動変換と AI 待ちの間の Enter では 1 番目のまま)。設定画面の白の配色(`asteria_settings_theme`)と、変換の品質の設定をなくした
([ADR 0097](adr/0097-no-quality-setting.md)、#360)。CI で作った MSI(5.12.6605.100)を利用者の PC に入れ、変換サーバーが GPU で動き、
設定画面から品質の行が消えたことを確かめた。

**v5.12.2(2026-12-21)**: 設定の思考時間を 1〜8 の 8 段階のスライダーにした(既定 6 = 前の「標準」。1〜5 は候補の生成の本数を
1〜5 本に絞る)。「打ち間違いを補正する」をオフにすると本当に補正しないようにした(既定オン。効いていなかった「AI で打ち間違いを補正する」は
設定画面から外した)。#356・#357、出す前の確認は [release-v5122-20261221](verification/release-v5122-20261221.md)。
CI で作った MSI(5.12.6602.100)を利用者の PC に入れ、変換サーバーが GPU で動くこと、設定画面に 8 段階が出ることを確かめた。
手で `mozc_server.exe` をもう 1 つ起動すると 0xC0000409 で終わるが、これは既に動いているときの終わり方で、v5.12.1 でも同じ(不具合ではない)。

**v5.12.1(2026-12-19)**: v5.12.0 で多くの PC の入力が止まった件を直した。CI で作った `mitsume_ggml.dll` が AVX-512 向けで、
AVX-512 のない CPU で変換サーバーが落ち続けた(#348・#350、[release-v5121-20261219](verification/release-v5121-20261219.md))。
今は AVX2 向けに作り、CI が AVX-512 の命令を数えて止める。v5.11.0 も GPU のない PC で同じだった。利用者の PC(Ryzen 7 5700X)に
v5.12.1 を入れ、mitsume が答えても落ちないことを確かめた。

## v5.12.0

## 方針(利用者、2026-12-18〜19)

精度の足し算より、軽く動く限界を詰める([light-limits-20261218](verification/light-limits-20261218.md))。

**v5.12.0**: 下の 3 つを出す。出す前の確認は [release-v5120-20261219.md](verification/release-v5120-20261219.md)
(判定用・heldout は v5.11.0 と 1 問ずつ同じ)。

- Eco を、GPU のある PC でも GPU を使わない mitsume の形にした(#344、ADR 0096 の追記)。mitsume はすべての PC に入る。
- GPU のある PC で AI を 1 組にした(#345): Space はエンジンだけ、Mozc 側の LLM は最初の Tab で読む。GPU のメモリ 4.1 → 2.6 GB。
- GPU が 10 秒以上休んだ後の打ち始めは、GPU が 0.4 秒以上遅れたら mitsume の答えを出す(#345、#346)。英字の残る読みは除く。
  この PC では起きた GPU の答えは 0.25〜0.30 秒で、mitsume の出番はまれ。状態ファイルの `bridge=` に回数が出る。

残り: PC 全体が固まる件(12/18 の 2 回のブルースクリーンは HX Stomp のドライバーの見込み、12/19 1:28 は ggml の CUDA の
異常終了)。異常終了の理由をファイルに残す・CUDA の失敗でサーバーごと落とさない、を次に。

## ノートの PC で作業を始めるとき(Claude Code がここから読む)

利用者は 2026-12-11、ノートの PC の環境でデバッグしたいと言った。ノートは内蔵 GPU だけで、v5.10.0 から既定で AI に使う。
経緯と見る所は、履歴の「ノートの内蔵 GPU で AI を動かす」にある。

- ノートには Mozc のビルド環境(デスクトップでは `D:\Asteria\mozc\base` の third_party にある LLVM・MSYS2・Qt)がない。ノートでは
  **再現と観察**をし、直したものはデスクトップ(`D:\Asteria\mozc\trees\<名前>`、`setup_mozc_tree.ps1`)でビルドする、と分けるのが早い。
  ノートでビルドまでしたいと言われたら、`docs/DEVELOPMENT.md` の 1 章で環境を作る(初回 70 分ほど)。
- 入っている版を確かめる: `Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\* | ? DisplayName -match Asteria`。
  公開中の最新は v5.17.0(5.17.6659.100)。
- 見るファイル: `%USERPROFILE%\AppData\LocalLow\Asteria\`(設定 `config1.db`、AI の状態 `kotori_ai_status.txt`、
  `asteria_usage.txt`、落ちたときの `crash\`)。設定や学習を変える試験の前は、このフォルダの `.db .txt .tsv .ini` を控えて、
  終わったら戻す(`mozc/tools/live_conversion_check.py` のやり方)。
- 実機の試験の道具は `eval/imebench/*.cs`。Windows に入っている `C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe`
  でコンパイルでき、ほかに何も入れなくてよい。Asteria の TSF の番号は CLSID `2A1ADAE4-8061-4AC0-A7D4-713BF8DCB591`、
  プロファイル `455A87E7-275F-4582-92CB-6600917A436D`(比べるときの Microsoft IME は `03B5835F-F03C-411B-9CE2-AA23E1171E36` /
  `A76C93D9-5523-4E90-AAFA-4DB112F9AC76`)。マウスとキーを実際に動かすので、走らせる前に利用者に一言伝える。

v5.11.0 より前の引き継ぎは [HANDOFF_HISTORY_20261223.md](HANDOFF_HISTORY_20261223.md)、もっと前は [HANDOFF_HISTORY_20261012.md](HANDOFF_HISTORY_20261012.md)。
