# 0139. winget には、Asteria-Setup.exe をそのまま載せる

- 状態: 採用(提出はメンテナの承認の後)
- 日付: 2027-01-02
- 関係: #509、[0092](0092-web-setup.md)(1 つの exe のインストーラー)、[0105](0105-notify-only-updates.md)(新しい版のお知らせ)

## 背景

winget は Windows の標準の、アプリを入れる道具。`winget install` と `winget upgrade` で入れたり更新したりしたいという声がある。

## 決めたこと

1. 載せるのは、公開ページと同じ `Asteria-Setup.exe`。種類は `burn`。winget が付ける `/quiet /norestart` で、画面を出さずに入る。
2. 名前・発行者・UpgradeCode は、インストーラー(`mozc/bundle/AsteriaSetup.wxs`)と同じにする。公開ページから入れた人の版も winget が見つけ、
   `winget upgrade` で更新できる。
3. 情報の作成は `mozc/tools/winget.py` で行う。microsoft/winget-pkgs への提出は自動にせず、版ごとにメンテナが中身を見て認めてから出す。

## 影響

- winget に載るのは、公開の後、Microsoft の審査が終わってからになる。
- `winget install` でも、AI のファイル(約 1.6 GB)は Asteria-Setup.exe が受け取る。
