"""winget(Windows の標準の、アプリを入れる道具)に載せる情報を作る(#509、docs/adr/0139)。

公開した版の Asteria-Setup.exe から、microsoft/winget-pkgs に出す 3 つの YAML を作る。出すのは利用者(メンテナ)の承認を得てから。

    python mozc/tools/winget.py v5.23.0 Asteria-Setup.exe --out <空のフォルダー> [--change "変わったところ"]...
    winget validate --manifest <できたフォルダー>
"""
import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

ID = "aruiki.Asteria"
REPOSITORY = "https://github.com/aruiki/Asteria-Japanese-IME"
SCHEMA = "1.10.0"
NAME = "Asteria日本語入力"
PUBLISHER = "aruiki, stemstudio.jp"  # mozc/bundle/AsteriaSetup.wxs の Manufacturer と同じ(入っている版を見つけるため)
UPGRADE_CODE = "{3D1B6A52-6E2C-4C55-9B77-0E3A9C5B2F41}"  # 同じく、Bundle の UpgradeCode


def yaml(data, indent=0):
    """入れ子の dict と list だけの、小さな YAML。文字列は JSON の形で書く(YAML としても正しい)。"""
    pad, out = "  " * indent, []
    for key, value in data.items():
        if isinstance(value, str) and "\n" in value:
            out.append(f"{pad}{key}: |-")
            out += [f"{pad}  {line}" for line in value.splitlines()]
        elif isinstance(value, list):
            out.append(f"{pad}{key}:")
            for item in value:
                if isinstance(item, dict):
                    first, *rest = yaml(item, indent + 1).splitlines()
                    out += [f"{pad}- {first.strip()}", *rest]
                else:
                    out.append(f"{pad}- {json.dumps(item, ensure_ascii=False)}")
        else:
            out.append(f"{pad}{key}: {json.dumps(value, ensure_ascii=False)}")
    return "\n".join(out) + "\n"


def manifests(version, sha256, changes=()):
    """ファイルの名前 → 中身。`version` は v を除いた版の番号。"""
    head = {"PackageIdentifier": ID, "PackageVersion": version}
    end = lambda kind: {"ManifestType": kind, "ManifestVersion": SCHEMA}  # noqa: E731
    installer = {
        **head,
        "Platform": ["Windows.Desktop"],
        "MinimumOSVersion": "10.0.17763.0",
        "InstallerType": "burn",
        "Scope": "machine",
        "InstallModes": ["interactive", "silent", "silentWithProgress"],
        "UpgradeBehavior": "install",
        "ElevationRequirement": "elevatesSelf",
        "AppsAndFeaturesEntries": [{"DisplayName": NAME, "Publisher": PUBLISHER, "DisplayVersion": version,
                                    "UpgradeCode": UPGRADE_CODE, "InstallerType": "burn"}],
        "Installers": [{"Architecture": "x64", "InstallerSha256": sha256.upper(),
                        "InstallerUrl": f"{REPOSITORY}/releases/download/v{version}/Asteria-Setup.exe"}],
        **end("installer"),
    }
    japanese = {
        **head,
        "PackageLocale": "ja-JP",
        "Publisher": PUBLISHER,
        "PublisherUrl": "https://github.com/aruiki",
        "PublisherSupportUrl": f"{REPOSITORY}/issues",
        "PackageName": NAME,
        "PackageUrl": REPOSITORY,
        "License": "AGPL-3.0",
        "LicenseUrl": f"{REPOSITORY}/blob/v{version}/LICENSE",
        "ShortDescription": "PC の中だけで動く AI で変換する、無料の日本語入力",
        "Description": "ひらがなを、文の意味に合う漢字かな交じり文に変換する日本語入力です。\n"
                       "AI は PC の中で動き、入力した文字をインターネットに送りません。",
        "Tags": ["ime", "japanese", "日本語入力", "かな漢字変換"],
        **({"ReleaseNotes": "\n".join(f"- {c}" for c in changes)} if changes else {}),
        "ReleaseNotesUrl": f"{REPOSITORY}/releases/tag/v{version}",
        **end("defaultLocale"),
    }
    english = {
        **head,
        "PackageLocale": "en-US",
        "PackageName": "Asteria Japanese Input",
        "ShortDescription": "A free Japanese input method that converts kana to kanji with AI running only on your PC",
        **end("locale"),
    }
    return {
        f"{ID}.yaml": yaml({**head, "DefaultLocale": "ja-JP", **end("version")}),
        f"{ID}.installer.yaml": yaml(installer),
        f"{ID}.locale.ja-JP.yaml": yaml(japanese),
        f"{ID}.locale.en-US.yaml": yaml(english),
    }


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("version"); p.add_argument("setup", type=Path)
    p.add_argument("--out", type=Path, required=True); p.add_argument("--change", action="append", default=[])
    args = p.parse_args(argv)
    version = args.version.removeprefix("v")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        p.error(f"版の番号ではない: {args.version}")
    folder = args.out / "manifests" / ID[0].lower() / Path(*ID.split(".")) / version
    folder.mkdir(parents=True, exist_ok=True)
    for name, text in manifests(version, hashlib.sha256(args.setup.read_bytes()).hexdigest(), args.change).items():
        kind = re.search(r'ManifestType: "(\w+)"', text)[1]
        schema = f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.{SCHEMA}.schema.json\n\n"
        (folder / name).write_text(schema + text, encoding="utf-8", newline="\n")
    print(folder)


if __name__ == "__main__":
    sys.exit(main())
