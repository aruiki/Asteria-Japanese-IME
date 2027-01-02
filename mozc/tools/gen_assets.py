"""Asteria日本語入力のインストーラ(WiX UI)の画像とライセンス文を作る。マークは kotori_mark.py(docs/adr/0019)。
使い方: python gen_assets.py <出力フォルダ> [--images-only]
"""
import argparse
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

from kotori_mark import INK_BOT_RGB, INK_TOP_RGB, SHU_RGB, product, render

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("out", type=Path)
parser.add_argument("--images-only", action="store_true", help="使用許諾とNOTICEは更新しない")
args = parser.parse_args()
out = args.out
out.mkdir(parents=True, exist_ok=True)
FONTS = Path("C:/Windows/Fonts")


def font(name, size, index=0):
    return ImageFont.truetype(str(FONTS / name), size, index=index)


def gradient(w, h, top, bottom):
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            t = (y / h) * 0.75 + (x / w) * 0.25
            px[x, y] = tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
    return img


# ようこそ・完了の画面(493x312)。左の 164px に藍の帯とマーク、右は Windows の画面の地の色(#F0F0F0)。
# チェックボックスとリンクは背景を透明にできず地の色で塗られるので、右側を同じ色にして帯を出さない
# (2026-10-24、白の上で灰色の帯が浮いていた)。
dlg = Image.new("RGB", (493, 312), (240, 240, 240))
panel = gradient(164, 312, (17, 28, 45), (13, 22, 36))
glow = Image.new("L", (164, 312), 0)
ImageDraw.Draw(glow).ellipse([-90, -80, 190, 170], fill=8)
glow = glow.filter(ImageFilter.GaussianBlur(44))
panel = Image.composite(Image.new("RGB", (164, 312), (55, 65, 77)), panel, glow)
mark = render(product, 132)
panel.paste(mark, (16, 44), mark)
d = ImageDraw.Draw(panel)
d.text((82, 206), "Asteria", font=font("NotoSerifJP-VF.ttf", 25), fill=(239, 224, 199), anchor="mm")
d.text((82, 236), "日本語入力", font=font("YuGothM.ttc", 14), fill=(176, 185, 195), anchor="mm")
d.rectangle([74, 262, 90, 264], fill=(239, 224, 199))
dlg.paste(panel, (0, 0))
dlg.save(out / "dialog.bmp")

# 上部の帯(493x58)。左は白(WiX がタイトルを置く)、右端にマーク。
ban = Image.new("RGB", (493, 58), (255, 255, 255))
d = ImageDraw.Draw(ban)
d.rectangle([0, 57, 493, 58], fill=(224, 224, 224))
icon = render(product, 48)
ban.paste(icon, (437, 5), icon)
ban.save(out / "banner.bmp")

if args.images_only:
    sys.exit(0)


# ライセンス(WixUI の同意画面)。RTF は日本語を \uN? で書く。
def rtf_escape(s):
    o = []
    for ch in s:
        if ch in "\\{}":
            o.append("\\" + ch)
        elif ch == "\n":
            o.append("\\par\n")
        elif ord(ch) < 128:
            o.append(ch)
        else:
            n = ord(ch)
            o.append(f"\\u{n if n < 32768 else n - 65536}?")
    return "".join(o)


text = """Asteria日本語入力 使用許諾と第三者ソフトウェアの表示

Asteria日本語入力(以下 Asteria)は Mozc(Copyright 2010-2026 Google Inc.、BSD-3-Clause)を改変した日本語入力です。Asteria は Google が提供・推奨するものではありません。Asteria 独自の部分(Mozc への変更、AI で文を選び直すエンジン、設定画面など、Copyright (C) 2026 aruiki, stemstudio.dev)は GNU Affero General Public License v3.0(AGPL-3.0)で提供します。全文はこの文書の最後にあります。ソースコードは https://github.com/aruiki/Asteria-Japanese-IME で入手できます。

本ソフトウェアは「現状のまま」提供され、明示または黙示を問わず、いかなる保証もありません。

同梱している部品とライセンス:
・Mozc: BSD-3-Clause(Google Inc.)
・Qt 6: LGPL-3.0(動的リンク。差し替え方とソースの入手先は NOTICE-third-party.txt)
・Microsoft Edge WebView2 SDK(ローダー): BSD-3-Clause 相当(Copyright Microsoft Corporation)。設定画面が使う。全文は NOTICE-third-party.txt
・llama.cpp / ggml: MIT(Copyright The ggml authors)
・LLVM OpenMP ランタイム(libomp.dll): Apache-2.0 WITH LLVM-exception
・zenz-v2.5-small: CC BY-SA 4.0(© Keita Miwa。元は ku-nlp/gpt2-small-japanese-char)。8 bit に量子化して同梱
・genmai-310M: CC BY-SA 4.0(subdiox。zenz-v2.5-medium © Keita Miwa を変換用に追加学習したもの。元は ku-nlp/gpt2-medium-japanese-char)。8 bit に量子化して同梱
・TinySwallow-1.5B: Apache-2.0(Sakana AI)。5 bit に量子化して同梱
・mitsume-v1-medium と mitsume-engine: Apache-2.0(sizumita)。辞書(mitsume フォルダの lexicon.dict)は Mozc(BSD-3-Clause)と SudachiDict(Apache-2.0)から作られたもの。GPU のない PC の変換に使う。全文は mitsume フォルダの LICENSE と NOTICE-third-party.txt
・カタカナ英語辞書: CC BY-SA 3.0(カタカナ語英字辞典コミュニティ、KEINOS、EDICT/EDRDG)。加工済みデータと出所は KotoriEnglish.tsv、KotoriEnglish-source.json、NOTICE-katakana-english.txt
・初期変換の追加連語: CC BY-SA 4.0(Wikipedia日本語版の執筆者、Keita Miwa)。短い連語へ加工。元のMozc40件はBSD-3-Clause。出典と変更内容は NOTICE-fast-collocations.txt
・用例由来の追加連語: Japanese Usage Dictionary、BSD-2-Clause(Hiroyuki Komatsu、Shoji Ogura、Tsuyoshi Horo)。引用例の抽出・末尾の活用展開。帰属と全文は NOTICE-fast-collocations.txt
・短文の追加語彙: SudachiDict 20261015、Apache-2.0。UniDic・NEologd等の全帰属と全文はNOTICE-short-lexicon.txt。全量Wikipedia頻度による選択・コスト加工はCC BY-SA 4.0(Wikipedia日本語版の執筆者、Keita Miwa)。加工TSVと生成記録を同梱
・新しい固有名詞の辞書: mozcdic-ut-jawiki(utuhiro78。日本語版 Wikipedia から作られた Mozc 向けの辞書)、CC BY-SA(Wikipedia日本語版の執筆者)。Mozc にない語だけを選び、品詞とコストを付けて name_lexicon.tsv として同梱
・単漢字の追加分の読みと異体字の関係: Unicode の Unihan データベース、Unicode License v3(Copyright 1991-2026 Unicode, Inc.)。全文は NOTICE-third-party.txt
・Microsoft Visual C++ ランタイム: Microsoft のライセンス

各ライセンスの内容・参照先と帰属表示は、インストール先(C:\\Program Files (x86)\\Asteria)の NOTICE-*.txt と documents フォルダにあります。

変換と AI の処理は、すべてこの PC の中で行います。打った文字や使い方の情報を、インターネットに送ることはありません。
新しい版があるかを 1 日に 1 回確かめ、あれば知らせます。勝手に入れることはありません。設定画面の「一般」で止められます。
"""
# Asteria 自身のライセンス(AGPL-3.0)の全文。同意画面とインストール先の license.rtf で渡す(2026-12-02)。
text += "\n\n■ Asteria のライセンス(GNU Affero General Public License v3.0)の全文\n\n" + (
    Path(__file__).resolve().parents[2] / "LICENSE").read_text(encoding="utf-8")
rtf = ("{\\rtf1\\ansi\\ansicpg932\\deff0{\\fonttbl{\\f0\\fnil\\fcharset128 Yu Gothic UI;}}"
       "\\viewkind4\\uc1\\pard\\f0\\fs18 " + rtf_escape(text) + "}")
(out / "license.rtf").write_text(rtf, encoding="ascii")

(out / "NOTICE-tinyswallow.txt").write_text(
    "Asteria日本語入力に同梱している言語モデル(LLM)\n\n"
    "TinySwallow-1.5B (c) Sakana AI\n"
    "  https://huggingface.co/SakanaAI/TinySwallow-1.5B\n"
    "  ライセンス: Apache License 2.0 https://www.apache.org/licenses/LICENSE-2.0\n\n"
    "変更点: 公開されている重みを llama.cpp で GGUF(f16)にし、Q5_K_M に量子化した。\n"
    "学習した内容は変えていない。\n\n"
    "llama.cpp / ggml (MIT): https://github.com/ggml-org/llama.cpp\n"
    "  インストール先の LICENSE-llama.cpp.txt を参照。\n", encoding="utf-8")

# 第三者の表示(作業カード 41、REQ-16-1)。全文は同じフォルダの LICENSE-*.txt と documents\credits_en.html。
# LICENSE-llvm-openmp.txt は llvm/llvm-project の llvmorg-20.1.0 の openmp/LICENSE.TXT
# (SHA-256 fdad1758a9e1f9d5a81e18879b3406772115edc92c24bfa36b70c654f325e8e4)、LICENSE-GPL-3.0.txt は
# Qt 6.9.1 のソースの LICENSES/GPL-3.0-only.txt をそのまま写したもの。
(out / "NOTICE-third-party.txt").write_text(
    "Asteria日本語入力に同梱している第三者のソフトウェア\n\n"
    "この PC のインストール先(C:\\Program Files (x86)\\Asteria)にあるファイルと、そのライセンスの一覧です。\n"
    "AI のモデルは NOTICE-zenz.txt と NOTICE-tinyswallow.txt にあります。\n"
    "カタカナ英語辞書は NOTICE-katakana-english.txt、加工済みデータは KotoriEnglish.tsv にあります。\n\n"
    "■ Mozc(mozc_*.exe、mozc_tip*.dll、辞書)\n"
    "  BSD-3-Clause、Copyright Google Inc. https://github.com/google/mozc\n"
    "  Asteria は Mozc を改変したもので、Google が提供・推奨するものではありません。\n"
    "  Mozc が使う Abseil、Protocol Buffers、Windows Implementation Library、IPAdic などの表示は\n"
    "  documents\\credits_en.html にあります。\n\n"
    "■ 単漢字の追加分(辞書)\n"
    "  元の一覧にない字の読みと、異体字の関係は Unicode の Unihan データベース(https://www.unicode.org/charts/unihan.html)から取り、\n"
    "  Asteria の一覧の形に加工した。全文:\n\n"
    "  UNICODE LICENSE V3\n"
    "\n"
    "  COPYRIGHT AND PERMISSION NOTICE\n"
    "\n"
    "  Copyright (c) 1991-2026 Unicode, Inc.\n"
    "\n"
    "  NOTICE TO USER: Carefully read the following legal agreement. BY\n"
    "  DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR\n"
    "  SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE\n"
    "  TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT\n"
    "  DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.\n"
    "\n"
    "  Permission is hereby granted, free of charge, to any person obtaining a\n"
    "  copy of data files and any associated documentation (the \"Data Files\") or\n"
    "  software and any associated documentation (the \"Software\") to deal in the\n"
    "  Data Files or Software without restriction, including without limitation\n"
    "  the rights to use, copy, modify, merge, publish, distribute, and/or sell\n"
    "  copies of the Data Files or Software, and to permit persons to whom the\n"
    "  Data Files or Software are furnished to do so, provided that either (a)\n"
    "  this copyright and permission notice appear with all copies of the Data\n"
    "  Files or Software, or (b) this copyright and permission notice appear in\n"
    "  associated Documentation.\n"
    "\n"
    "  THE DATA FILES AND SOFTWARE ARE PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY\n"
    "  KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF\n"
    "  MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF\n"
    "  THIRD PARTY RIGHTS.\n"
    "\n"
    "  IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE\n"
    "  BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,\n"
    "  OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,\n"
    "  WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,\n"
    "  ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA\n"
    "  FILES OR SOFTWARE.\n"
    "\n"
    "  Except as contained in this notice, the name of a copyright holder shall\n"
    "  not be used in advertising or otherwise to promote the sale, use or other\n"
    "  dealings in these Data Files or Software without prior written\n"
    "  authorization of the copyright holder.\n"
    "\n"
    "■ mitsume(mitsume_ggml.dll、mitsume フォルダ)\n"
    "  mitsume-engine(https://github.com/sizumita/mitsume-engine)と mitsume-v1-medium\n"
    "  (https://huggingface.co/sizumita/mitsume-v1-medium)。Apache License 2.0、Copyright sizumita。\n"
    "  全文は mitsume\\LICENSE。GPU のない PC の変換に使う。mitsume_ggml.dll は ggml(MIT、Copyright The ggml\n"
    "  authors)を含む。Windows 用にリンクするライブラリを 1 つ足す修正を加えて作った(変更点は Asteria の\n"
    "  リポジトリの training/mitsume にある)。\n"
    "  mitsume\\lexicon.dict は Mozc(BSD-3-Clause、Copyright Google Inc.)と SudachiDict(Apache-2.0、\n"
    "  Copyright Works Applications Co., Ltd.)から作られたもの。\n\n"
    "■ Qt 6.9.1(Qt6Core.dll、Qt6Gui.dll、Qt6Widgets.dll、platforms\\qwindows.dll)\n"
    "  GNU Lesser General Public License v3.0(LGPL-3.0)。全文は documents\\credits_en.html の「Qt Base」、\n"
    "  LGPL-3.0 が取り込んでいる GNU GPL v3.0 の全文は LICENSE-GPL-3.0.txt。\n"
    "  Asteria は Qt を改変していません。設定画面(mozc_tool.exe)が上の DLL を動的に読み込みます。\n"
    "  - ソース: https://download.qt.io/archive/qt/6.9/6.9.1/submodules/qtbase-everywhere-src-6.9.1.tar.xz\n"
    "  - ビルドの手順: Mozc の src/build_tools/build_qt.py(Asteria が固定している Mozc のコミットのもの。\n"
    "    https://github.com/aruiki/Asteria-Japanese-IME の docs/DEVELOPMENT.md)\n"
    "  - 差し替え方: 同じ版(6.9.x)で、同じ設定でビルドした DLL を、インストール先の同じ名前のファイルと\n"
    "    置き換えると、その Qt で動きます。\n"
    "  - Asteria のソース一式(Mozc への変更を含む)は上のリポジトリで公開しています。\n\n"
    "■ Microsoft Edge WebView2 SDK 1.0.3179.45(WebView2LoaderStatic.lib を mozc_tool.exe に静的リンク)\n"
    "  設定画面を Edge の表示部品(WebView2)で開くために使います。WebView2 の実行環境は同梱しません\n"
    "  (Windows に入っているものを使い、なければ以前の設定画面を開きます)。\n"
    "  Copyright (C) Microsoft Corporation. All rights reserved.\n\n"
    "  Redistribution and use in source and binary forms, with or without\n"
    "  modification, are permitted provided that the following conditions are\n"
    "  met:\n\n"
    "     * Redistributions of source code must retain the above copyright\n"
    "  notice, this list of conditions and the following disclaimer.\n"
    "     * Redistributions in binary form must reproduce the above\n"
    "  copyright notice, this list of conditions and the following disclaimer\n"
    "  in the documentation and/or other materials provided with the\n"
    "  distribution.\n"
    "     * The name of Microsoft Corporation, or the names of its contributors\n"
    "  may not be used to endorse or promote products derived from this\n"
    "  software without specific prior written permission.\n\n"
    "  THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS\n"
    "  \"AS IS\" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT\n"
    "  LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR\n"
    "  A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT\n"
    "  OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,\n"
    "  SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT\n"
    "  LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,\n"
    "  DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY\n"
    "  THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT\n"
    "  (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE\n"
    "  OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.\n\n"
    "■ llama.cpp / ggml b11259(llama.dll、ggml*.dll)\n"
    "  MIT License、Copyright The ggml authors。全文は LICENSE-llama.cpp.txt。\n"
    "  https://github.com/ggml-org/llama.cpp の公式の Windows ビルドを使用しています。\n"
    "  ggml-base.dllだけは同じb11259のソースから再構築しています。\n"
    "  変更: context bufferの確保失敗をNULL/例外で返し、IME全体の強制終了を避けます。\n"
    "  変更箇所とビルド手順: AsteriaのMozcパッチ内src/bazel/llama_oom.patchとBUILD.llama_cpp.bazel。\n\n"
    "■ 短文の追加語彙(short_lexicon.tsv)\n"
    "  SudachiDict 20261015、Works Applications Co., Ltd.、Apache-2.0。\n"
    "  UniDic・NEologd等の全帰属・ライセンス全文はNOTICE-short-lexicon.txt。\n"
    "  名詞をMozcの品詞・共通語彙コストへ対応し、既存の読み/表記を上書きしない。\n"
    "  全量Wikipedia頻度による選択・コスト加工はCC BY-SA 4.0。\n"
    "  Wikipedia日本語版の執筆者、Keita Miwa / zenz-v2.5-dataset。\n"
    "  加工済みTSVと固定生成記録short_lexicon.jsonを同梱する。\n\n"
    "■ 新しい固有名詞の辞書(name_lexicon.tsv)\n"
    "  mozcdic-ut-jawiki(utuhiro78、https://github.com/utuhiro78/mozcdic-ut-jawiki、\n"
    "  コミット cd3c637e2e41042da3d66e6268891d619eb8951f)。日本語版 Wikipedia から作られた辞書。\n"
    "  CC BY-SA、Wikipedia日本語版の執筆者。\n"
    "  変更: Mozc の辞書と短文の追加語彙にない(読み, 表記)だけを選び、\n"
    "  品詞(固有名詞・一般)と固定のコストを付けた。加工した辞書も CC BY-SA で配布する。\n\n"
    "■ 初期変換の追加連語(fast_collocations.txt)\n"
    "  CC BY-SA 4.0、Wikipedia日本語版の執筆者、Keita Miwa。\n"
    "  zenz-v2.5-datasetのWikipedia学習区間から短い連語へ加工。\n"
    "  取得区間・変更・帰属はNOTICE-fast-collocations.txtとfast_collocations.json。\n"
    "  元のMozc40件はBSD-3-Clause。\n\n"
    "■ 用例由来の追加連語\n"
    "  Japanese Usage Dictionary 2025-01-25、BSD-2-Clause。\n"
    "  Copyright 2011 Hiroyuki Komatsu, Shoji Ogura, Tsuyoshi Horo。\n"
    "  引用用例の短い連語を抽出し、末尾をMozcの活用規則で展開。\n"
    "  出典とライセンス全文はNOTICE-fast-collocations.txt。\n\n"
    "■ LLVM OpenMP ランタイム(libomp.dll)\n"
    "  Apache License 2.0 with LLVM Exceptions。全文は LICENSE-llvm-openmp.txt。\n"
    "  https://github.com/llvm/llvm-project(llama.cpp の公式の Windows ビルドに含まれるもの)。\n\n"
    "■ Microsoft Visual C++ ランタイム(vcruntime140*.dll、msvcp140*.dll)\n"
    "  Microsoft Visual Studio のライセンスで再配布が認められたもの。\n", encoding="utf-8")
print("ok", sorted(p.name for p in out.iterdir()))

# 追加学習した派生モデルの表示も生成元へ保持する。
(out / "NOTICE-zenz.txt").write_text('Kotori IME に同梱している言語モデル\n\nzenz-v2.5-small (c) Keita Miwa\n  https://huggingface.co/Miwa-Keita/zenz-v2.5-small\n  ライセンス: CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/\n  元にしたモデル: ku-nlp/gpt2-small-japanese-char (CC BY-SA 4.0)\n\ngenmai-310M (c) subdiox\n  https://huggingface.co/subdiox/genmai-310M\n  ライセンス: CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/\n  元にしたモデル: zenz-v2.5-medium (c) Keita Miwa (CC BY-SA 4.0)、ku-nlp/gpt2-medium-japanese-char (CC BY-SA 4.0)\n\n変更点: 公開されている重みを llama.cpp の convert_hf_to_gguf.py で GGUF にし、\n8 bit(q8_0)に量子化した。語彙と学習した内容は変えていない。\nこれらのファイル(zenz-v2.5-small-q8_0.gguf、genmai-310M-q8_0.gguf)は同じ CC BY-SA 4.0 で\n利用できる。\n\nllama.cpp (MIT): https://github.com/ggml-org/llama.cpp\n\n', encoding="utf-8")
