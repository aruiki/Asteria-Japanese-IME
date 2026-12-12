# 現在の引き継ぎ(2026-12-11、#308 を直した・ノートでの作業)

## ノートの PC で作業を始めるとき(Claude Code がここから読む)

利用者は 2026-12-11、ノートの PC の環境でデバッグしたいと言った。下の「ノートの内蔵 GPU で AI を動かす」から始める(ノートは内蔵 GPU だけ)。

- ノートには Mozc のビルド環境(`D:\dev\mz` の third_party にある LLVM・MSYS2・Qt)がない。ノートでは**再現と観察**をし、
  直したものはデスクトップ(`D:\dev\mz-*` の作業ツリー、`setup_mozc_tree.ps1`)でビルドする、と分けるのが早い。
  ノートでビルドまでしたいと言われたら、`docs/DEVELOPMENT.md` の 1 章で環境を作る(初回 70 分ほど)。
- 入っている版を確かめる: `Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\* | ? DisplayName -match Asteria`。
  公開中の最新は v5.9.0(5.9.6564.100)。#308 を直した手元の版 5.9.6565.100 はデスクトップの
  `D:\dev\bins\Asteria64-local-20261211-308.msi`(1.6 GB。ノートで要るなら USB などで写す)。
- 見るファイル: `%USERPROFILE%\AppData\LocalLow\Asteria\`(設定 `config1.db`、AI の状態 `kotori_ai_status.txt`、
  `asteria_usage.txt`、落ちたときの `crash\`)。設定や学習を変える試験の前は、このフォルダの `.db .txt .tsv .ini` を控えて、
  終わったら戻す(`mozc/tools/live_conversion_check.py` のやり方)。
- 実機の試験の道具は `eval/imebench/*.cs`。Windows に入っている `C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe`
  でコンパイルでき、ほかに何も入れなくてよい。Asteria の TSF の番号は CLSID `2A1ADAE4-8061-4AC0-A7D4-713BF8DCB591`、
  プロファイル `455A87E7-275F-4582-92CB-6600917A436D`(比べるときの Microsoft IME は `03B5835F-F03C-411B-9CE2-AA23E1171E36` /
  `A76C93D9-5523-4E90-AAFA-4DB112F9AC76`)。マウスとキーを実際に動かすので、走らせる前に利用者に一言伝える。

## ノートの内蔵 GPU で AI を動かす(2026-12-11 の利用者の依頼「ノートで GPU 動かすしくみにして」)

ノートは**内蔵 GPU だけ**(利用者の答え)。今は専用 GPU(VRAM 3 GB 以上)がないと AI は CPU の Low で動き、内蔵 GPU は
設定「内蔵 GPU で AI を動かす(試験的)」をオンにしたときだけ使う(docs/adr/0078)。内蔵 GPU は実機で一度も確かめて
いないので既定はオフにしている。ノートでの進め方:

1. **測る**: デスクトップの `D:\dev\bins\notebook-kit`(105 MB。main の状態の `session_handler_main` など)をノートに写し、
   Asteria を入れた状態で `python mozc/tools/notebook_igpu_check.py --exe <notebook-kit>\session\session_handler_main.exe --out <出力>`。
   日常の文 40 問を CPU と内蔵 GPU で流し、正解数・Space から候補までの時間・使った機器を `notebook_igpu_check.json` に出す。
   一時的なプロファイルで動くので、利用者の設定と学習には触らない。キーやマウスは動かさない。
   デスクトップでは通しで動くことを確かめた(5 問。CPU は「機器: CPU」、オンにした回は専用 GPU が選ばれた)。
2. **使ってみる**: 速く、落ちなければ、ノートの設定画面で「内蔵 GPU で AI を動かす」をオンにして PC を再起動し、
   「AI 変換」タブの状態の文と普段の入力の固まり方を利用者と確かめる(0024 で固まった原因は LLM と上限なしの待ちで、
   内蔵 GPU では入れていない)。
3. **仕組みにする**: 結果がよければ、専用 GPU がない PC では内蔵 GPU を自動で使う(既定をオンにする、または
   GPU の名前と測った速さで決める)変更を ADR 0078 に書き足して入れる。遅い・不安定なら、その数値を ADR 0078 に残して
   既定はオフのままにする。

## #308(アプリに戻ったときのクリックがダブルクリックになる)を直した(PR #310、main に入った・未リリース)

入力モードの共有(カード 84、既定でオン)が、フォーカスが戻った瞬間に compartment と IMM の状態を書いていた。クリックで
アプリを前に出すときは Windows がその「押す」を処理している最中なので、同じ「押す」がもう一度読まれ `WM_LBUTTONDBLCLK` に
なっていた。当てはめを 0 ms のスレッドのタイマーに遅らせた。デスクトップの実機で、直す前は共有オン 6/12・オフ 0/12、
直した後は共有オン 0/12(`eval/imebench/DblClickProbe.cs`)。共有は `eval/imebench/ShareProbe.cs` で 16/16。

残っていること:

- #309(Tab で表示中の予測候補が作り直されて入れ替わる)は報告者のパッチを取り込んで直した(PR、未リリース)。
  窓に予測が出ているときの Tab は、出ていた候補を同じ並びのまま選ぶ(docs/adr/0081 の要件 12 に追記)。
  返事の下書きはデスクトップの `D:\dev\mz-309-reply.md`。
- #308・#309 の報告者への返事は、リリースのときに文面を利用者に見せてから送る。
- #295(あおにしき → 安青錦)を直した(PR、未リリース)。公開辞書に正しい読みで入っていない語を手で足す一覧
  `src/data/kotori/name_additions.tsv`(パッチ 0003)を作り、辞書に加えるうえ、AI はこの語を含む文を選ぶ
  (含む文がなければ辞書の答え。ユーザー辞書の語と同じ)。新しい名前の報告はこの一覧に 1 行足す。
- 「足が痛いので今日は医者に行く」→「今日歯医者」を直した(PR、未リリース)。助詞 1 文字と漢字 1 文字だけが違う候補は、
  意味を見る判定役の点で決める([記録](verification/particle-split-20261212.md))。開発用のセットは変わらない。
  「電気を消してね → 消して寝」は文末の「ね」なので、この直しの外(残り)。
- 打ち終えてすぐ Space を押すと、一回目だけ辞書の答えが出ることがあった(利用者、2026-12-12。「全体的な精度はどう」が
  「制度」)。Space は裏で用意した変換をそのまま出すが、その結果に AI の答えがない(裏の計算が失敗した・間に合わなかった)
  ときも使っていた。今は、文全体の候補があるのに AI の答えがなければ、Space のときに変換し直して AI に選ばせる
  (`EngineConverter::Convert`)。裏の計算でエンジンが AI の採点をできずに辞書の順のまま返したときは、それを AI の答えとして
  覚えない。手元のセッションの評価(すぐ Space)では原因の形を再現できず、日常・同音語・短い文の 241 問は前後で 1 番目が
  全部同じ。いったん入れた理由の記録(#317)は、利用者の指示で外した。
- 文脈つきの学習が、利用者が何も選び直さずに確定した文まで「AI の答えを退けた」と覚えていた。12-09 に辞書の順の
  「悪しが痛いので今日歯医者に行く」(AI の答えが間に合わなかった)をそのまま確定し、それ以来毎回この文が出ていた
  (利用者の `asteria_context.tsv` に 2 行)。今は、候補を選んだ文節(確定のときに RERANKED)があるか、利用者が文節の
  区切りを変えた(`Segments::kotori_user_resized`、`Converter::ResizeSegment` で立てる)ときだけ覚える。
  学習ずみの誤りは消えないので、この PC の 2 行は手で消した。
- 残り: 「なおる」は手がかりがないと辞書も AI も「治る」にする(「これは直ってないよ」「まだ直ってない」が「治」)。
  病気・怪我の文は「治」で正しい。直すには、手がかりのないときの既定を「直」に寄せる調整が要る(未着手)。
- 下の v5.9.0 の「残っていること」もそのまま(#295 は上のとおり)。

---

# 現在の引き継ぎ(2026-12-09、v5.9.0: 誤変換をまとめて直した)

v5.9.0 を出した([カード 99](tasks/done/99-dict-ai-batch.md)、[出す前の確認](verification/release-v590-20261209.md))。
中身:

- **新しい固有名詞の辞書**: mozcdic-ut-jawiki から Mozc にない語(約 94 万語)を Mozc とエンジンの両方の辞書に入れた。
- **AI の上書きの歯止め**(前の文がないとき): 送り仮名だけの違いは差 8、別の語・かなを漢字にする違いは差 0.3 未満なら
  辞書の 1 番目を残す。AI が変えたときは辞書の 1 番目を 2 番目の候補に置く。[記録](verification/ai-override-20261208.md)
- **長い前の文**: エンジンも C++ の経路と同じ長さ(生成 120 文字・採点約 256 文字)を使う。
- **待ちと負荷**: 打ちかけのローマ字の読みは手が止まるまで先回りの変換を始めない。古い読みの先回りの変換は打ち切る。
  [記録](verification/latency-20261209.md)
- **評価の道具**: `eval_baseline.py` はエンジンの読み込みを待つ(待たないと起動し直した直後の問題が AI なしだった)。
  先回りの変換を変えたら、`session_eval.py` で英語の名前と打ち間違いのセットも流す(`eval_baseline.py` には出ない)。

残っていること:

- #295(あおにしき → 安青錦)は 2026-12-12 に直した(上)。報告者への返事は文面を利用者に見せてから送る(#296 晴れ風は直った)。
- 「電気を消してね」→「電気を消して寝」、「足が痛いので今日は医者に行く」→「今日歯医者」は、変換の AI が強く推す
  外れ。意味を見る AI ははっきり正解を推しているので、語が違うときだけ意味を見る AI に任せる案がある(未着手)。
- 普段の失敗集め(設定「プライバシー」の直近の変換の記録)は利用者の手元で続ける。

---

# 現在の引き継ぎ（2026-12-07、夜の配色・Mozc と一緒に入れる不具合）

**次の作業(2026-12-08)**: 誤変換(辞書の弱さ・AI の上書き・機能の甘さ)は、ブランチ `fix/dict-ai-batch` に手元で直してため、
main とリリースは最後に 1 回にまとめる([カード 99](tasks/99-dict-ai-batch.md))。このブランチには PR #305(設定画面の色、
利用者の返事待ち)も取り込んである。

公開している最新版は v5.7.0(2026-12-03、思考時間「速い・標準・じっくり」とカタカナ英語)。次の版に入るもの:

- **夜の配色**(#299、main に入った): 設定画面・変換候補の窓・インストーラー・アイコンを PV と同じ黒と虹色にした。
  虹色は「オン」「選んだもの」「月」にだけ使う。候補の窓は Windows の明るい・暗いに関係なくこの配色(ハイコントラストを除く)。
  アイコンは `mozc/tools/night_mark.py` で作る。[見た目と方針](design/2026-12-night/README.md)。
  未確認: 実機でのタスクバー・言語バーのアイコン、150% 以外の倍率での候補の窓。
- **Mozc・Mozkey と一緒に入れると動かない**(#297、PR #298 で main に入った。次のリリースに含まれる): Mozc と同じ TSF の登録番号を
  見ていたのを Asteria の番号にした。Windows Sandbox で Mozkey v1.2.0 と一緒に入れて、登録が Asteria のフォルダを指し、
  変換できることを確かめた(直す前は Mozkey の TIP の DLL まで消えていた)。報告者への返事はリリースのときに送る。
- **PV**: `D:\dev\pv-2026-12` に 46 秒の版(利用者が承認)。サイトや README にはまだ載せていない。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-12-02、v5.6.3: 打ち間違いの直し・速さ・弱い GPU・AGPL）

この日に v5.6.2 と v5.6.3 を公開した(Setup.exe、Sandbox で前の版からの更新を確認済み)。

- **打ち間違いの直し**(#280・#288): 1 番目に子音が残る形(休みまs)と、キーの抜け(充電が切れす)も直す。読みを 6 件・
  読みごとに 3 文を AI に選ばせ、直す差は 0(打ち間違いの起こりやすさの減点はそのまま)。判定用の打ち間違い 299 → 343/420、
  正しく打った文は 408/420 のまま。[記録](verification/engine-typo-leftover-20261202.md)
- **速さ**(#283・#285・#286): 打ち間違いの候補作りを AI の選び直しと並べ、さらに CPU のいくつかに分けた。エンジンは変換サーバーの
  起動時に読み込み、1 回試しに変換して温める。打ってすぐ Space(日常の文)中央値 約 330 → 約 140 ms、起動して最初の変換
  約 1.3 → 約 0.5 秒。生成を省く案は判定用で外れが増えたので採らなかった(`ASTERIA_LM_GEN_GAP` は評価用)。
  [記録](verification/engine-speed-20261202.md)
- **弱い GPU**(#287): エンジンは C++ とは別に自分のモデルを読むので、変換サーバーの GPU のメモリは 2.1 → 3.9 GB。
  GPU のメモリが 5,632 MiB 未満ならエンジンを使わない(打ち間違いの直しと英語の名前は 6 GB 以上の GPU だけ)。
  [記録](verification/weak-gpu-20261202.md)
- **ライセンス**(#279): Asteria 自身は AGPL-3.0-only、著作権の表示は「Copyright (C) 2026 aruiki, stemstudio.jp」
  (ソフトの「Asteria について」、DLL・EXE の詳細、インストーラの発行元・使用許諾、README)。
- **README**: いつもの IME(Microsoft IME・Google日本語入力)との比べ方、Microsoft IME の実測(48% / 85%)、
  中身は「LLM(大規模言語モデル)」、支援リンク「Claude の利用料を支援する」。
- **公式サイト**: stemstudio.jp/asteria の書き出しを `D:\dev\asteria-site-export`(v5.6.3 に合わせ済み)。サイトのプロジェクトで
  置き換えるのは利用者の判断。
- 残り:
  - エンジンと C++ が同じモデルを 2 回読む。1 つにまとめれば 4 GB の GPU でも打ち間違いの直しが使える。
  - 3 GB 未満の GPU は CPU。軽い zenz だけを GPU に載せると速くなるかを測る。
  - 2 か所以上の打ち間違い。
- 公開の注意: 「Mozc (Windows)」を stable で動かしている間は main にマージしない(同じ ref の push でキャンセルされる)。

---

# 現在の引き継ぎ（2026-12-01、v5.6.0: Setup.exe・NVIDIA の高速化を自動・AI の選び直しのエンジン）

利用者の指示(2026-12-01): AI の選び直しを MSI に入れて進める。配布は Setup.exe、NVIDIA の高速化は既定で入れる。最新版を公開する。

- **v5.5.x から入るように**(#267・#269): MSI の版の先頭 2 つを `mozc/VERSION`(5.6.0)にする。Rust 版の残り
  (古い IME の登録・DLL・「アプリ」の項目・Package Cache・入力方式の一覧の項目)を `CleanupRustAsteria` で片付け、
  5.5.x からの更新でも一覧に Asteria を足す(`RUSTUPGRADING`)。
- **Setup.exe**(#268): Burn のセットアップを `mozc/bundle` に戻した(ADR 0091・0092)。高速化の MSI は 1.1.11259
  (Rust 版の高速化を置き換える)。Setup.exe の下では古いセットアップの登録を Burn に任せる(`BURNMSIINSTALL`)。
  `mozc/tools/sandbox_upgrade_test.ps1` で Windows Sandbox に「古い版 → 新しい版」を入れて確かめる(5.5.3 → 5.6.0 で確認済み)。
- **AI の選び直しのエンジン**(#270): `asteria_engine.dll` と辞書を MSI に入れ、既定で使う(`ASTERIA_RUST_ENGINE=0` で止める)。
  v5.4.0 と同じモデル + CUDA で 1091 → 1097/1281(直った 10・外れた 4)、Space の待ちは同じ(p95 16 ms)。
  [記録](verification/v560-engine-ship-20261201.md)
- 残り:
  - エンジンを使うと C++ の経路(打ち間違いの補正・英単語)を通らない。「れらく → 連絡」「Python環境」が外れる。
    エンジン側で打ったキーから読みの候補を作る(ADR 0093 の段 2c)。
  - 120 文字を超える読みを一度に変換すると遅い(最大 2.5 秒、v5.4.0 は 0.7 秒)。
  - main の README はまだ v5.5.2(Rust 版)の説明。**外に見える変更なので利用者に確認する**。
- 公開の手順: Actions「Mozc (Windows)」を stable で実行するだけ。最後の「Asteria-Setup.exe と公開」が Setup.exe を作り、
  2 つの MSI を `aruiki/asteria-downloads` の `v<版>` に置いてから、本体のリリースを `Asteria-Setup.exe` と `checksums.txt`
  だけで出す(ADR 0091)。v5.8.0 までは Setup.exe を手で作って付けていた(v5.8.0 は一時 MSI だけが付き、リンクが切れていた)。
  配布用のリポジトリに書く token を secret の `ASTERIA_DOWNLOADS_TOKEN` に置く必要がある(ないと公開の前で止まる)。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-11-30、Mozc の殻と Rust のエンジン・v5.4.0 への戻し）

v5.5.x(Rust で IME 全体を作り直した版)は Windows との相性の不具合が続いた。利用者と決めた方針は、Windows との
接点を Mozc に戻し、AI で文を選び直す部分だけを Rust の `asteria_engine.dll` にすること(ADR 0093、#258)。
精度は「打ったキーを観測、読みを仮説」(noisy channel)を中心に設計する。

- 精度の出どころ: 辞書やラティスではなく AI の選び直しの層(heldout 96.0 → 98.7%、AJIMEE 93.5 → 95.5%。
  AI なしでは Mozc と Rust はほぼ同じ)。[記録](verification/engine-vs-ai-20261130.md)
- 段 1(#260): `asteria-engine`(`Engine::choose`・`learn`・別スレッドの `EngineHandle`)と `asteria-engine-ffi`
  (C の ABI v1、キーの並びと時刻を最初から含む)。`asteria-ime-eval` は `choose` を使う形にし、646 問 × AI の有無で
  前と完全に同じ。[記録](verification/engine-ffi-parity-20261130.md)
- #261(マージ済み): ureq の HTTPS に TLS の実装を明示(Mozc の CI のモデル取得が「no TLS backend」で落ちていた)。
- **main の Mozc 版は v5.5.0 で v5.1〜5.2 ごろに戻っていた**(#262 の [点検](verification/patch-0002-audit-20261130.md))。
  #263(マージ済み)で `mozc/`・`training/`・`eval/imebench/`・Mozc の CI を v5.4.0 に戻した。CI の MSI はビルド・テスト・
  installer_smoke まで成功(v5.5.0 以降で初めて)。
- **開発はローカルのビルドで回す**(利用者の指示)。CI の MSI は 1 回 1 時間半(ビルド 58 分・テスト 14 分)、
  ローカルは `setup_mozc_tree.ps1` で同じビルドが 3 分、CI と同じテスト 26 件が 3 分。#264 で MSI を PR では作らず、
  main に入った後と手での実行だけにした。木は `D:\dev\mz-v540`、変換器の保存は `D:\dev\bins\v540`。
- #266(段 2b): ローマ字のキーの評価セット。打ち間違い 1 か所で今のエンジンは 0.7%(打ち間違いなしは 98.6%)。
  [記録](verification/romaji-eval-baseline-20261130.md)
- 次: 段 0a(asteria-downloads の v5.5.x と README を Mozc 版に合わせる。**外に見える操作なので利用者に確認する**)、
  0c(v540 の変換器で基準値。ローマ字のセットも Mozc 版で測る)、2(Mozc の `LmRewriter` から DLL を呼ぶ。既定はオフ)。
  次の Mozc 版のリリースは `mozc/VERSION` を 5.6.0 以上にする。
- 名前の統一(kotori → asteria)は、v5.4.0 のパッチの上で `make_patches.sh` を使って別の PR で行う。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-11-05、誤変換の報告と回帰ゴールデンを main へ統合）

利用者の依頼「誤変換をデータにできない」への対策。**#211(回帰ゴールデン)と #212(誤変換の報告)は
main へ統合済み**(#211 merge 021f292、#212 merge 88fc30b)。CI の MSI は 3.34.6494.100 で
installer_smoke も成功。

- 91: `eval/sets/asteria-regression-golden.json`、`mozc/tools/regression_add.py`、`mozc/tools/eval_regression.sh`。
  初期 3 問を実変換器で 3/3([記録](verification/regression-golden-20261105.md))。
- 92: 設定「プライバシー → 誤変換の報告」(既定オフ)。直近 20 件をこの PC に残し、設定画面から確認・
  書き出し・消去。パスワード欄・シークレットでは記録しない。`session_handler_main` の実経路で、
  オン=1 件、オフ・シークレット・パスワード=0 件。抽出した MSI の実 UI で表示・消去も確認
  ([記録](verification/recent-conversions-20261105.md))。
- CI: PR の全チェック成功。MSI 3.34.6494.100(1,665,924,089 bytes、SHA-256 9f520a99…c9bd)で
  installer_smoke の install/input/uninstall が成功(native_tsf、8 checks、errors 0)。
- 導入確認: 同じコードのローカル MSI 3.34.6494.100 を実機へ導入し、実 TSF で
  `くうかんこうへんちょうき → 空間光変調器` が記録されることを確認(設定はオフに戻し、記録は消去)。
- 残り: 書き出しの保存ダイアログの実保存、保護欄の AI/学習(CI でも未検証
  `secure_field_internal_ai_or_learning_verified: false`)。導入したのは公開リリースではないローカルビルド。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-11-04、v5.1.0 一貫性・堅牢性・Issue #208・Unreal の判定役）

利用者の依頼は「堅牢性と一貫性の目標を設定して開発」「Issue に基づく一貫性・堅牢性」「High・Unreal の大きなモデルの
仕組み」。方針(利用者): 多少待っても正しい答え。Mozc の答えへ戻したり、AI の計算を省いたりしない(カード 89)。

- 利用者の PC で 1 回目だけ外れた原因は、Asteria 時代の区切りの学習(boundary.db)。AI がオンなら覚えた区切りで切り直さない。
- 時間の上限で AI の結果を捨てない(GPU の上限 2 → 5 秒)。Space を待っていても打ち間違いの補正を同じ深さで探す。
  辞書にある 4 文字以下の読みは直さない。文を作り直す LLM の補正は変換で使わない(正解が増えず待ちだけ延びた)。
- #208: 別案は AI の点の順、辞書にない作文は Mozc の候補の後ろ、英字表記は一覧の後ろ。
- High・Unreal: 大きな LLM を判定役(点差の小さい意味の選び分けだけ採点し直す)にした。Llama-3.1-Swallow-8B-v0.5 を Unreal に
  載せた(判定用の文脈の選択 225 → 228)。High は同じモデルの Q3_K_M(225 → 229)。置き場は aruiki/Llama-3.1-Swallow-8B-v0.5-GGUF。
- 道具: `consistency_check.py`(押し方・学習の有無で 1 番目が変わらないか)、`oracle_check.py`(外れを作る側/採点に分ける)。
  記録: docs/verification/v501-consistency-20261104.md。Mozc の作業ツリーは `~/ag16` の枝 `asteria/candidate-order`。
- 残り: 文脈の選択の外れ 62 のうち 44 は候補にあるのに点で負けた(合わせ方の改善)。この PC の Claude アプリの入力欄で
  前の文が IME に届いているかは未確認。Word の実入力。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-11-03、v5.0.0 genmai・新しい設定画面・Eco・追加の AI）

利用者の依頼は「すべてまとめて 5.0.0 を作る」。要件は利用者と決めた(docs/adr/0085、0086、カード 86・87)。

- 変換の中心の zenz を genmai-310M にした(判定用: 普段使い 116 → 118/120、文脈の選択 214 → 225/297)。打ち間違いの
  補正は zenz-small で判定し、genmai のときは Space の後の補正を 100 ms までにした(重い文の待ちを抑える)。
- 段階: Eco(zenz-small だけ、LLM なし)・Standard(genmai と TinySwallow)。High・Unreal は設定画面からダウンロードする
  追加の AI で採点する形にしたが、候補(Qwen3-4B・Qwen3-8B・sarashina2.2-3b)がどれも Standard を上回らなかったので
  表は空(選べない)。仕様に「設定画面のダウンロードだけは通信してよい」例外を足した。
- 設定画面は HTML(WebView2、docs/adr/0084)。記録: docs/verification/v5-models-20261103.md、web-settings-20261103.md。
- Hugging Face の CLI(hf)でアカウント aruiki にログイン済み(OAuth、2026-12-03 まで)。追加の AI を置くときに使う。
- 残り: 上回る大きい AI を探す、Word の実入力(この PC の Office はライセンス切れ)。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-11-03、HTML の設定画面）

利用者の依頼「設定ソフトの質を格違いに」に、設定画面を HTML で作り Edge の表示部品(WebView2)で開く形にした
([ADR0084](adr/0084-web-settings.md)、カード 86)。v4.2.0 の公開の後の枝 `feat/web-settings`。

- 設定は変えたらすぐ保存。画面と mozc_tool の間は JSON(`AsteriaSettingsBridge`、載せた項目だけ・型と範囲を確かめる)。
  WebView2 がない PC と `ASTERIA_CLASSIC_SETTINGS=1` では今までの Qt の画面。キーの割り当て・ローマ字の表・ユーザー辞書は
  Qt のまま濃紺の Fluent の見た目にそろえた。WebView2 SDK 1.0.3179.45(BSD 相当)を静的リンク(使用許諾に追加)。
- 検証: [記録](verification/web-settings-20261103.md)。テスト 14 件、実機で開く・保存が届く・戻せる。
- 見本のデータで画面を見る: `python -m http.server --directory ~/ag16/src/gui/config_dialog/web` を開く(WebView2 の外では見本で動く)。
- 残り: WebView2 のない PC・ハイコントラストの実機。Mozc の作業ツリーは `~/ag16` の枝 `asteria/web-settings`。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-11-03、v4.2.0 入力中の窓・同じ間違いを二度しない・設定画面）

利用者の依頼は Issue #205(手を止めるたびに候補の窓が出る)への対応と、「使用感が自然で、普段使いの精度を上げる」目標、
設定画面の質の向上。要件は利用者と対話で決めた(カード 85)。

- 入力中の窓は続きの予測だけ、AI を待たずにすぐ出す([ADR0081](adr/0081-hide-suggestion-window.md))。窓は出力で隠し、候補作りは
  続ける(止めると Space の結果が変わる)。同じ文の選び直しを文ごと覚える・英字は半角から・濁点の付け忘れ([ADR0082](adr/0082-same-mistake-never-twice.md))。
  設定画面の作り直し([ADR0083](adr/0083-settings-redesign.md))。応援のお願いの通知(0x80070490 を失敗と扱っていた)を直した。
- 検証: [記録](verification/hide-suggestion-window-20261102.md)。普段使いの判定用 115 → 117/120、回帰 0、同じ間違い 22/22。
  利用者の PC(3.34.6467.100)で受入れ 8/8・Edge 12/12。
- 残り: 普段使いの判定用 99% と打ち間違いの補正の伸びは、同梱のモデルでは届かない(High も Standard と同じ)。大きいモデルを試すには
  利用者の許可が要る。Word の実入力は `local_install_check.py word` で回せるが、この PC は Office のライセンス切れの案内で打てない。
- Mozc の作業ツリーは `~/ag16` の枝 `asteria/hide-suggestion-window`。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-10-28、v4.0.0 選べる新機能の版）

**v4.0.0 は 2026-10-28 に Latest で公開し、利用者の PC に公開した MSI(3.34.6462.100)を導入して確かめた。** 公式サイトと
stemstudio.jp/asteria も更新済み。次の版の候補: 英語の名前をローマ字のまま打てる機能(PR #203、[ADR0080](adr/0080-romaji-english-names.md)、既定オフ)。

利用者の依頼は「ライブ変換及びその他の最新機能を追加した v4.0.0 を開発・公開。内蔵 GPU への対応も同時に」。方針(2026-10-28):
精度は頭打ちになりつつあるので、精度の高さを土台に、使う人が選べるひねった機能を足す。新機能は既定オフで、オフのときの
精度と速さを変えない。

- ライブ変換([ADR0077](adr/0077-live-conversion.md))、同音語のヒント([ADR0079](adr/0079-homophone-hints.md))、
  内蔵 GPU([ADR0078](adr/0078-integrated-gpu.md)、試験的・実機未検証)。打ち間違いの補正の事後確率版(ADR0076、PR #201)を含む。
- 検証: [記録](verification/v4-features-20261028.md)。オフでは既存の評価の正解数が同じ(交互の A/B で確認)。オンの未確定の表示は
  Space の 1 番目と全セットで一致。利用者の PC に 3.34.6461.100 を導入し、受入れ 8/8・二重入力 26/26・Edge 12、ライブ変換の実入力 4/4。
- 残り: 内蔵 GPU の実機、候補のクリック、Office などのアプリ。Mozc の作業ツリーは `~/ag16` の枝 `asteria/v4`。
- 評価の道具: `session_eval.py --live`(ライブ変換の表示)、`live_conversion_check.py`(導入済みの IME で、設定を一時的にオンにして実入力)。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-10-28、打ち間違いの補正を事後確率で決める）

利用者の指摘「補正の仕組みが論理的でない」を受け、打ち間違いの補正の決め方を「P(打ったキー | 意図した読み) × P(文 | 前の文脈)」の事後確率(境目 2/3)に置き換えた([ADR0076](adr/0076-typo-posterior.md))。打ち間違いの率は論文の数値(Dhakal 2018、Grudin 1983。データは同梱しない)。点の差 5、3 文字以下は補正しない、ず/づ だけ緩める などの決まりは外した。未公開(MSI は作っていない)。

- 同じ日に v3.2.0 と続けて測った全セット・全タイミングで、v3.2.0 から外れた問は 0。打ち間違いは 24・16・15 で同じ、ふつうの文の Space の p95 は 1〜2 ms の差。専門+ご は「語」のまま。[検証記録](verification/typo-posterior-20261028.md)。
- 残り: しんかんせで のように手を止めた 0.7 秒にぎりぎりの問は揺れる(今日は v3.2.0 でも 3 回中 1 回)。調整用の choice-dev は 221 → 219(補正の書き換えではなく LLM の状態の揺れ)。正解数そのものは増えていない。
- 評価は `mozc/tools/regression_matrix.py`(全セット × 3 タイミングを 1 つずつ順に測って比べる)。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-10-27、v3.2.0 学習と安定化の版）

**v3.2.0 は 2026-10-28 に Latest で公開し、利用者の PC に導入して実入力で確かめた(3.34.6460.100、[記録](verification/context-choice-20261027.md))。**

利用者の依頼は「文脈に合った語を選べるようにして v3.2.0 として公開」と、途中で加わった「製品としての安定化」。判定用のセットで精度が上がらなかったため、利用者の指示(2026-10-27)で「精度は v3.1.0 と同じ」と明記して、学習と安定化の版として公開する。

- 文脈つきの学習([ADR0075](adr/0075-context-aware-learning.md)): 選び直した語を、近くの語を手がかりに覚え、同じ手がかりのときだけ効かせる。学習の流れ 5/5(起動し直し・学習履歴のクリアも)。既定の手がかり(同音の語 325 組)と、漢字の語の入れ替えだけ LLM の重みを上げる比べ直しも入れた。
- 判定用のセット(文脈の選択・文章)は v3.1.0 と同じで改善なし。既存のセットの回帰は全タイミングで 0、同音語 38 → 39、Space の待ちは同じ。連続操作 4500 回で落ちない。[検証記録](verification/context-choice-20261027.md)。
- 残り: Google 日本語入力との文章の比較(実入力が要る)、調整中に 1 度だけ評価のサーバーが終わった原因(再現せず。`session_eval.py` が記録を残すようにした)、精度の改善(LLM 自身が外す文が多く、モデルを変えない範囲では動かせなかった)。
- Mozc の作業ツリーは `~/ag16`。評価の道具: `session_eval.py`、`score_context_choice.py`、`compare_runs.py`、`learning_flow.py`、`session_soak.py`。評価を並べて走らせない(止めた評価の子のプロセスが残り、結果が混ざった)。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-10-27、v3.1.0 安定版）

利用者の依頼は「変換精度が下がる不具合が起きない安定版 v3.1.0」。IME の最適化は「精度が下がる不具合や、たまに外れる原因をなくす」ことを優先する。v3.1.0 は v3.0.0 に打ち間違いの補正の強化([ADR0074](adr/0074-key-level-typo-correction.md))と、点検で見つけた不具合の修正を入れた版。モデル・辞書・AI の結果を待って候補を出す方式(ADR0067)・インストーラーは v3.0.0 のまま。

- 打ち間違い 40 問: 手を止めて Space 17 → 24、すぐ Space 4 → 16、0.15 秒後 4 → 15。日常・短文・同音語・AJIMEE は全タイミングで正解数が同じで、v3.0.0 で正しかった文が外れたものは 0。[検証記録](verification/key-typo-correction-20261026.md)。
- 点検で見つけて直した不具合: その場の変換で深い探索が Space を待たせる、すぐ Space を押すと打ち間違いが直らない(v3.0.0 から。打ち直すと直る原因の 1 つ)、自然な文を別の語に変える、時間切れで見つけた直しを捨てる。
- 直さず記録したもの: AI を通すとかえって外れる 4 文(厚い本→熱い本 など、v3.0.0 から。モデルの好み)。利用者の 5 例は 3 例だけ直る。打ち間違いのある文は Space の待ちが延びる。
- Mozc の作業ツリーは `~/ag16` の枝 `asteria/key-typo-correction`。ビルドは `target/accuracy-guide/run_ag16_bazel_v1.py`(`MSYS_NO_PATHCONV=1`)。Qt のテストは CI と同じく `QT_PLUGIN_PATH`・`PATH`・`QT_QPA_PLATFORM=offscreen` を渡す。

---

以下は過去の引き継ぎ（履歴）。

# 現在の引き継ぎ（2026-10-22、短文語彙v4を配布準備へ）

利用者指定は「変換精度の高い日本語IME」。単語/短文/前文なしの辞書・頻度・連語と紹介の改善は[カード81](tasks/81-accuracy-guide.md)、[ADR0068](adr/0068-short-input-lexicon.md)、[全比較](verification/short-input-lexicon-20261022.md)へ記録した。

全量Wikipedia4.13GB/重複等除外15,896,922本文で選んだ115,318語のv4を配布準備候補に固定。開発短文はAIなし111→113、Standard118→118。未使用短文120件を規則固定後に一度だけ開き、AIなし106→109・Standard113→115、各改悪0、候補包含116→118。辞書由来304件の探索診断はStandard286→293だが、一般精度へ読み替えない。この最終結果を使ったコスト/参照の追加調整は行わない。

連語v5は意味の改悪があり不採用、AI専用素材v6も追加の正解数改善0なので今回の配布へ含めない。元のR66f4d665枝/原票は保持し、語彙だけのsource7702a998cからパッチ/同梱/CIへ接続する。AI主体の非同期候補表示・既存34,661連語・モデル・二重入力修正を維持する。

紹介は製品PR183/全7CI→main05d70edとkanai PR12/13で公開済み。README/Release4配置、サイト14配置/20ファイルSHA、Release資産不変を確認。Aboutも更新。記録PR184作成後、GitHub APIがアカウント停止HTTP403を返したため公開/CIは停止中。同時刻の非認証閲覧でもRelease/公式サイト各404を確認し、公開済みという履歴と現在の閲覧不能を区別する。ローカルはsourcec80d4ebc/実MSI3.34.6443.100のbuild・同梱・評価済み辞書のサーバー埋込み・通常Session28/追加13・C++299・再構成140ソースが成功。MSI SHA2b42bc58b32a21910c277701430d9e8a4206e6b517bd9ab1b6530fdd9ba0d446、NotSigned。[固定原票](verification/artifacts/short-input-quality-20261022.json)。次はGitHub回復後に公開先の旧4資産を再確認し、用意したデータ資産を公開→新PR/全Windows CI→同じMSIの実導入/入力/削除とGoogle比較へ進む。公開v2.0.0にはまだ新辞書を含めていない。

Google現行版同条件比較、新MSI/active TIP・実アプリAI寄与、低性能実機、保護欄内部、旧版更新、再起動、独立verifierは未完了。製品完成ではなく、独立FAILと.goal-complete不作成を維持。

---

以下はRC4時点と二重入力調査開始時点の履歴。

# 現在の引き継ぎ（2026-10-21、最新候補の二重入力確認→v2.0.0）

最新依頼は署名なしの正式v2.0.0公開。利用者の二重入力報告を受け、修正・再ビルドも許可された。ただし導入済み3.34.6438.100が古く、現在は解消している可能性も指摘されたため、まず最新RC4/6440で再現確認する。再現した原因は修正し、再現しない場合は憶測で本体を変更しない。[カード83](tasks/done/83-v2-stable-and-duplicate-input.md)。実デスクトップは操作せず、固定MSIの使い捨てWindows CIで確定イベントとホスト文字列を記録する。まだv2.0.0は公開していない。

比較run39575173488で両版のSpace直後Enterに、確定結果と同じpreeditが残った。非同期変換と確定が同じOutputへ追記される原因を修正した。source785bd83a7f236b49925f7a83764d5beadf3bb378、修正前のSpace/Tab2回帰失敗→修正後C++371件成功、GPU/CPUの隔離Session各4条件成功、再生成patch140ソース一致。[検証記録](verification/duplicate-commit-20261021.md)。固定RC4ではEdge textareaの実二重表示も再現した。実一覧を開く手順へ試験を補正し、RC4のnative28条件は既知のSpace直後Enterだけが失敗、残る27件が成功した。補正Edgeも全14件中13件成功、同じSpace直後Enterの実二重だけが失敗。新MSI用の全42条件の判定手順を確認できた。次は新MSIの実TSF28条件とEdge14条件、全CI、版/SHA/対応ソースを確認してv2.0.0公開へ進む。

直前の販促刷新は完了。README、月ロゴによる3画像、添付文を活かした導入ガイド・RC4本文を公開した。[素材](marketing/README.md)、[確認記録](verification/marketing-refresh-20261021.md)、[カード82](tasks/done/82-marketing-refresh.md)。100 build入力と実MSIのハッシュ一致を確認。PR178/179とkanai PR8/9を統合し、公式サイト全7ページも配備6afbd5a/Pages run39535159315で公開した。20ファイルのHTTP200/SHA一致、公開画面7ページ×PC/390pxを確認。この時点では本体や版を変更していなかった。

[v1.1.4-rc.4を公開済み](https://github.com/aruiki/Asteria-Japanese-IME/releases/tag/v1.1.4-rc.4)。採点済み候補保持と予測期限の修正を製品パッチ/新MSIへ反映した。公開4資産を再取得し、全バイト・同梱・アイコンが一致。[公開記録](verification/release-v1.1.4-rc.4-20261021.md)。

## 公開ソースとMSI

PR176は全8CI成功後、main feaeddc3ee40a9efc3ab4049166e042fef1d69faへmerge commitで統合。製品head 813e78aa568826b1cf68eeeab494616d82b3b8a0、CI checkout ed86426e326770f837401069f58e41bf75cdc993、統合commitのtreeは同一。Mozc source039a7251fa16a77a91cb67f5158e20073a3f3762、140 source再構成一致、98+2入力blobを固定。

[Windows run39433685950](https://github.com/aruiki/Asteria-Japanese-IME/actions/runs/39433685950)で同じMSIのbuild・C++・Qt・同梱検査・候補8項目・導入/再導入/入力/削除が成功。版3.34.6440.100、SHA-256 2b37f6fbdcb069251e820e2009b096111cc2253e79ffac65d973fa11ce18e301。導入server/renderer/TIPと管理展開した実バイトが一致した。

RC4はprerelease=true/Latest=false、既存RC2のLatest区分は不変。AuthenticodeはNotSigned。同一MSI/同じbootの再導入を旧版更新/再起動の検証へ読み替えない。

## 実装と固定実モデル検証

[採点済み候補保持](verification/scored-alternatives-20261020.md)は有限採点済みの別仮説を最大8件、読みと既存文節keyが合う場合だけ保持。第一候補/ユーザー辞書を保ち、新規代替はNO_LEARNING。700ms予算・閾値・モデルは不変。期限後の部分集合を通常cacheへ保存せず、弱い続きは本文の先頭を置き換えない。

最終ソースでC++445件・工具2件成功。同じモデル/DLL・辞書・データ・評価器で978の第一候補が全一致、Standard AJIMEE前文あり188/200・なし175/200を維持。候補包含は前文なし189→193/200、あり193→195/200、改悪0。最終300例も290/300、全出力一致。予測29例は先頭一致12→12、上位3一致19→20、改悪0・確定差0。第一候補精度や速度の改善とはしない。

固定EXEの隔離Sessionと実GPUで欠落2候補の実ID選択・表示・確定、AI待機/編集/取消/保留Enter/後続打鍵、Tab、[文脈引継ぎ](verification/queued-context-20261019.md)、通常変換/保存を確認。[AI主体の候補表示](adr/0067-ai-first-candidate-publication.md)を維持する。ローカル詳細検査と新MSIのEDIT/RichEdit受入れは別の証拠。

推論DLLの追加監査で、4モデルと他の推論DLLは評価時と全バイト一致。ggml-base.dllのSHA差はCOFF時刻欄の3バイトだけで、その他全バイトは一致した。新MSIの実モデル/DLLでも実GPUの欠落2候補の選択・表示・確定が成功。元の不一致原票と差の全バイト検査を[公開記録](verification/release-v1.1.4-rc.4-20261021.md)に残した。

## 残る製品検証

実アプリGPU AI ON/OFF寄与、複数アプリ、低性能実機、保護欄内部のAI/学習、旧公開版更新、再起動、独立verifierは残る。配布情報のremaining_verificationへ7範囲をnot_verified、product_complete=falseとして保存。製品完成や.goal-completeにしない。

次の製品検証は、導入済みMSIとactive TIPのSHAを固定し、実アプリでGPU AI ON/OFFの候補差と表示/Space/確定の一致を確認する。複数アプリ・低性能・内部privacy・旧版更新/再起動・独立verifierもそれぞれの条件で確認する。今回の限定受入れを代用しない。

[通常変換の条件](NORMAL_CONVERSION.md)、[精度改善カード81](tasks/81-accuracy-guide.md)、[測定値の紹介条件](BENCHMARKS.md)。規約は[AGENTS.md](../AGENTS.md)、コマンドは[DEVELOPMENT.md](DEVELOPMENT.md)。
