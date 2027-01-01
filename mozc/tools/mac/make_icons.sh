#!/usr/bin/env bash
# Mac 版のアプリのアイコン(.icns)と、候補の窓の下に出る小さな印を、Windows 版と同じ絵から作る(docs/adr/0043、0128)。
# 出力は大きいバイナリなので、パッチには入れず、作業ツリーを作るときに生成する(setup_mozc_tree.sh が呼ぶ)。
#
# 使い方: make_icons.sh <Mozc の src>
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
images="$1/data/images/mac"
icons="$root/docs/design/2026-10-asteria/icons"
[ -d "$images" ] || { echo "$images がない" >&2; exit 1; }
work="$(mktemp -d "${TMPDIR:-/tmp}/asteria-icons.XXXXXX")"
trap 'rm -rf "$work"' EXIT

set="$work/product_icon.iconset"
mkdir "$set"
# macOS のアイコンは、絵の幅が全体の 80.5%(1024 のうち 824)。Windows 版の絵は 87.5%(16・32 では 100%)なので、
# Dock や Finder でほかのアプリより大きく見える。一番大きい絵の周りに余白を足し、そこから全部の大きさを作る。
sips --padToHeightWidth 1114 1114 "$icons/asteria-origami-v3-1024.png" --out "$work/fit.png" > /dev/null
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

# 候補の窓の印。高精細の画面でもぼけないよう、2 つの大きさを 1 つの TIFF に入れる。
sips -z 16 16 "$icons/asteria-origami-v3-16.png" --out "$work/logo.png" > /dev/null
sips -z 32 32 "$icons/asteria-origami-v3-32.png" --out "$work/logo@2x.png" > /dev/null
tiffutil -cathidpicheck "$work/logo.png" "$work/logo@2x.png" -out "$images/candidate_window_logo.tiff" > /dev/null
