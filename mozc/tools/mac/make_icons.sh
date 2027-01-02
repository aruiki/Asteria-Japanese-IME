#!/usr/bin/env bash
# Mac 版のアプリのアイコン(.icns)を、Windows 版と同じ三日月の絵から作る(mozc/tools/night_mark.py、docs/adr/0128)。
# 出力は大きいバイナリなので、パッチには入れず、作業ツリーを作るときに生成する(setup_mozc_tree.sh が呼ぶ)。
# 入力メニューのアイコンは別(パッチの data/images/mac/make_mode_icons.swift)。
#
# 使い方: make_icons.sh <Mozc の src>
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
images="$1/data/images/mac"
icon="$root/docs/design/2026-12-night/asteria-icon.png"
[ -d "$images" ] || { echo "$images がない" >&2; exit 1; }
work="$(mktemp -d "${TMPDIR:-/tmp}/asteria-icons.XXXXXX")"
trap 'rm -rf "$work"' EXIT

set="$work/product_icon.iconset"
mkdir "$set"
# macOS のアイコンは、板の幅が全体の 80.5%(1024 のうち 824)。Windows 版の絵は 92% なので、そのままでは Dock や
# Finder でほかのアプリより大きく見える。周りに余白を足し、そこから全部の大きさを作る。
sips --padToHeightWidth 1171 1171 "$icon" --out "$work/fit.png" > /dev/null
png() { sips -z "$1" "$1" "$work/fit.png" --out "$set/icon_$2.png" > /dev/null; }
png 16 16x16
png 32 16x16@2x
png 32 32x32
png 64 32x32@2x
png 128 128x128
png 256 128x128@2x
png 256 256x256
png 512 256x256@2x
png 512 512x512
png 1024 512x512@2x
iconutil --convert icns --output "$images/product_icon.icns" "$set"
