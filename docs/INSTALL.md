# Asteria 日本語入力 導入ガイド

Windows 10 (1809 以降) / Windows 11（64-bit）向けの純 Rust 製・ローカル AI 日本語 IME です。モデル・辞書・推論ランタイムはすべてインストーラに同梱されています。

## ダウンロードとインストール

1. [GitHub Releases 最新版](https://github.com/aruiki/Asteria-Japanese-IME/releases/latest) から **`Asteria-Setup.exe`**（約 1.5 MB）をダウンロードして実行します（管理者の確認で「はい」）。インストール中に本体（約 1.5 GB）を、対応する NVIDIA GPU があれば CUDA アドオン（約 0.5 GB）も、自動でダウンロードします。インターネット接続が要るのはインストールと更新のときだけです。
   - 必要なファイルはこれ 1 つだけです。NVIDIA GPU を検出した場合は、高速化用の CUDA アドオンも自動で入ります。
2. 完了後、**Windows + Space** で「**Asteria 日本語入力**」に切り替えます。設定画面はスタートメニューまたはデスクトップの「Asteria」から開けます。

手動でのモデル配置や追加コマンドは不要です。旧版からの更新時も、版付き TSF DLL 機構により開いているアプリを閉じずにそのまま上書き更新できます。

新しい版が出たら、パソコンを起動した後に画面の右下の窓で（版ごとに 1 回）、または設定画面を開いたときに、変わったところと一緒にお知らせします。全画面のアプリを使っている間は出しません。「ダウンロード」を押すとブラウザーが新しい `Asteria-Setup.exe` を受け取るので、開いて入れてください。Asteria が勝手に受け取ったり、入れたりすることはありません。新しい版があるかを確かめる通信を止めるには、窓の「今後は知らせない」を押すか、設定画面の「一般」→「新しい版が出たら知らせる」をオフにします。v5.15.0 までの版にはお知らせが届かないので、一度だけ手で入れ直してください。

- **動作環境**: メモリ 8 GB 以上（16 GB 推奨）、ディスク空き約 2.0 GB。
- **GPU / CPU 動作**: 専用 GPU（VRAM 3 GiB 以上。Vulkan か、NVIDIA の CUDA）でローカル AI が高速動作します。専用 GPU のない PC では、CPU 向けの軽い AI で動作します。内蔵 GPU で動かすことも、設定の「AI モデル」で選べます。専用 GPU が 2 つ以上あるときは、「AI を動かす GPU」で選べます。
- **対応しない環境**: ARM 版の Windows では使えません（インストーラーが知らせます）。

## SmartScreen が表示されたとき

配布インストーラは**未署名**です。実行時に「Windows によって PC が保護されました」という SmartScreen 画面が表示される場合がありますが、これは新規・未署名のオープンソース配布物に対して表示される確認画面です（[Microsoft 公式説明](https://learn.microsoft.com/ja-jp/windows/apps/package-and-deploy/smartscreen-reputation)）。

配布元が `github.com/aruiki/Asteria-Japanese-IME` の Releases であることを確認したうえで、**詳細情報 → 実行** でインストールを進められます。なお、「実行」が許可されない管理対象 PC や、Microsoft Defender 等から具体的な脅威名が表示された場合は実行しないでください。

## SHA-256 によるファイル照合

各リリースには `checksums.txt` を添付しています。インストールには不要で、ダウンロードしたファイルに改ざんや破損がないか確かめたいときだけ使います。PowerShell で：

```powershell
Get-FileHash -Algorithm SHA256 .\Asteria-Setup.exe
```

表示されたハッシュ値が `checksums.txt` に書かれた値と一致すれば、公開したファイルそのままです。

使い方・設定・アンインストール・データ管理は [使い方ガイド](USER_GUIDE.md) をご覧ください。[README へ戻る](../README.md)。

## インターネットにつながらない PC に入れる

[asteria-downloads](https://github.com/aruiki/asteria-downloads/releases) の同じ版のリリースから `AsteriaModels64.msi` と `Asteria64.msi`（と、NVIDIA GPU の PC なら `AsteriaCuda64.msi`）を取り、`Asteria-Setup.exe` と同じフォルダーに置いて実行します。同じ名前のファイルが隣にあれば、インストーラーはダウンロードせずにそれを使います。
