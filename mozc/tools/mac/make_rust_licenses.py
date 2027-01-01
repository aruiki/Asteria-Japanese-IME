#!/usr/bin/env python3
"""Mac 版のエンジン(asteria_engine.dylib)に入る Rust のライブラリの一覧と、使用許諾の全文を 1 つのファイルにする。

使い方: make_rust_licenses.py [--root リポジトリ] [--engine asteria_engine.dylib] 出力ファイル

ネットワークには出ない。cargo が取得してあるソース(~/.cargo/registry)と、Rust の道具に付いてくる
標準ライブラリの表示(share/doc/rust)から読む。ビルドのときだけ動くもの(proc-macro、build.rs)は、エンジンに入らないので
載せない。使用許諾のファイルがないライブラリがあれば、何も書かずに止まる。
"""

import argparse
import html
import os
from pathlib import Path
import re
import subprocess
import sys

PACKAGE = 'asteria-engine-ffi'
TARGET = 'aarch64-apple-darwin'
LICENSE_FILE = re.compile(r'(?i)^(licen[cs]e|copying|copyright|notice|unlicense)([-_. ].*)?$')
LINE = '=' * 78
# 標準ライブラリそのもの(Rust の本体の使用許諾)
STD_ITSELF = {
    'alloc', 'compiler_builtins', 'core', 'panic_abort', 'panic_unwind', 'proc_macro', 'profiler_builtins',
    'rustc_std_workspace_alloc', 'rustc_std_workspace_core', 'rustc_std_workspace_std', 'std', 'std_detect',
    'sysroot', 'test', 'unwind',
}
# 標準ライブラリに入っているのに、Rust の道具の表示から漏れているもの。どちらかを選べるので、Apache-2.0 の全文を付ける。
# 使用許諾は crates.io の登録による。ほかに漏れが見つかったら、止めて人が確かめる。
STD_UNLISTED = {'addr2line': ('Apache-2.0 OR MIT', 'https://github.com/gimli-rs/addr2line')}


def run(*command, cwd=None):
  result = subprocess.run(command, cwd=cwd, capture_output=True, encoding='utf-8')
  if result.returncode:
    sys.exit(f'{" ".join(command)} が失敗した:\n{result.stderr}')
  return result.stdout


def read(path):
  return path.read_text(encoding='utf-8', errors='replace').replace('\r\n', '\n')


def linked_crates(root):
  """エンジンにリンクされる、外から来たライブラリの一覧。

  cargo tree は、試験だけで使うものも手元にないと失敗する。build_engine.sh が、先に cargo fetch でそろえる。
  """
  tree = run(
      'cargo', 'tree', '--locked', '--offline', '-p', PACKAGE, '--target', TARGET,
      '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}\t{l}\t{r}', cwd=root,
  )
  registry = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo')) / 'registry/src'
  found = {}
  for line in tree.splitlines():
    package, license_id, repository = line.split('\t')
    repository = repository.removesuffix(' (*)')  # 2 回目に出たものの印
    m = re.match(r'(\S+) v(\S+)(.*)', package)
    if '(/' in m[3]:  # このリポジトリの crates(Asteria 本体の使用許諾)
      continue
    folders = list(registry.glob(f'*/{m[1]}-{m[2]}'))
    if not folders:
      sys.exit(f'{m[1]} {m[2]} のソースが {registry} にない。先にエンジンを作る')
    found[m[1], m[2]] = {
        'name': m[1], 'version': m[2], 'license': license_id, 'repository': repository, 'folder': folders[0],
    }
  return [found[key] for key in sorted(found)]


def license_files(package):
  files = [p for p in package['folder'].iterdir() if p.is_file() and LICENSE_FILE.match(p.name)]
  return [(p.name, read(p)) for p in sorted(files)]


def standard_library():
  """Rust の標準ライブラリと、その中で使っているもの。Rust の道具に付いてくる表示から、Mac に入るものだけを取る。"""
  sysroot = Path(run('rustc', '--print', 'sysroot').strip())
  docs = sysroot / 'share/doc/rust'
  page = read(docs / 'COPYRIGHT-library.html')
  in_tree, rest = re.split(r'<h2 id="out-of-tree-dependencies">', page)
  in_tree = in_tree.split('<h2 id="in-tree-files">')[1].split('</h2>', 1)[1]
  plain = html.unescape(re.sub(r'<[^>]+>', '', in_tree))
  notice = '\n'.join(re.sub(r'\s+', ' ', l).strip() for l in plain.splitlines() if l.strip())
  texts = [(f.name, read(f)) for f in (
      docs / 'licenses' / name
      for name in ('MIT.txt', 'Apache-2.0.txt', 'LLVM-exception.txt', 'Unicode-3.0.txt')
  )]
  entries = [{
      'title': 'Rust の標準ライブラリ(' + run('rustc', '--version').split(' (')[0] + ')',
      'license': 'MIT OR Apache-2.0(一部は下の表示のとおり)',
      'url': 'https://github.com/rust-lang/rust',
      'files': [('COPYRIGHT-library', notice)] + texts,
  }]
  # この Mac 向けの標準ライブラリに入っているものの名前
  rlibs = {
      re.match(r'lib(.+)-[0-9a-f]+\.rlib$', p.name)[1]: p
      for p in (sysroot / f'lib/rustlib/{TARGET}/lib').glob('lib*.rlib')
  }
  unlisted = set(rlibs) - STD_ITSELF
  for block in rest.split('<h3>')[1:]:
    title = html.unescape(block.split('</h3>')[0]).replace('\U0001f4e6', '').strip()
    name, version = re.match(r'(.+?)-(\d.*)$', title).groups()
    if name.replace('-', '_') not in rlibs:
      continue
    unlisted.discard(name.replace('-', '_'))
    files = [
        (html.unescape(a), html.unescape(b).strip('\n') + '\n')
        for a, b in re.findall(
            r'<summary><code>(.*?)</code></summary>\s*<pre>(.*?)</pre>', block, re.S
        )
    ]
    entries.append({
        'title': f'{name} {version}(標準ライブラリの中)',
        'license': html.unescape(re.search(r'<b>License:</b>\s*(.*?)</p>', block, re.S)[1]),
        'url': f'https://crates.io/crates/{name}/{version}',
        'files': files,
    })
  if unlisted - set(STD_UNLISTED):
    sys.exit(f'Rust の道具の表示にないもの(使用許諾を確かめる): {sorted(unlisted - set(STD_UNLISTED))}')
  for name in sorted(unlisted):
    version = re.search(rb'/' + name.encode() + rb'-(\d[\d.]*)/', rlibs[name].read_bytes())
    entries.append({
        'title': f'{name} {version[1].decode() if version else ""}(標準ライブラリの中)',
        'license': STD_UNLISTED[name][0],
        'url': STD_UNLISTED[name][1],
        'files': [texts[1]],
    })
  return entries


def check_engine(engine, packages):
  """エンジンの中に残っているソースの名前が、一覧に全部あるか(一覧と違う版から作ったエンジンを見つける)。"""
  listed = {f'{p["name"]}-{p["version"]}' for p in packages}
  inside = {
      m.decode() for m in re.findall(
          rb'registry/src/[^/\x00]+/([A-Za-z0-9_+.-]+)/', Path(engine).read_bytes()
      )
  }
  if not inside:
    sys.exit(f'{engine} の中に、ライブラリの名前が見つからない')
  if inside - listed:
    sys.exit(f'エンジンに入っているのに、一覧にない: {sorted(inside - listed)}')


def main():
  parser = argparse.ArgumentParser(description=__doc__)
  parser.add_argument('output', type=Path)
  parser.add_argument('--root', type=Path, default=Path(__file__).resolve().parents[3])
  parser.add_argument('--engine')
  args = parser.parse_args()

  packages = linked_crates(args.root)
  if args.engine:
    check_engine(args.engine, packages)
  entries = [{
      'title': f'{p["name"]} {p["version"]}',
      'license': p['license'] or '下の全文のとおり',
      'url': p['repository'] or f'https://crates.io/crates/{p["name"]}/{p["version"]}',
      'files': license_files(p),
  } for p in packages] + standard_library()
  missing = [e['title'] for e in entries if not e['files']]
  if missing:
    sys.exit('使用許諾のファイルが見つからない: ' + '、'.join(missing))

  # 同じ文は 1 回だけ載せる(空白と改行の違いは同じとみなす)。
  texts = {}
  for entry in entries:
    entry['numbers'] = []
    for name, text in entry['files']:
      item = texts.setdefault(' '.join(text.split()), {'number': len(texts) + 1, 'text': text, 'users': []})
      item['users'].append(f'{entry["title"]}: {name}')
      if item['number'] not in entry['numbers']:
        entry['numbers'].append(item['number'])

  out = [
      'Asteria日本語入力(Mac 版)のエンジンが使う Rust のライブラリ',
      '',
      '文を選び直すエンジン(asteria_engine.dylib)を作るときに組み合わせるライブラリと、その使用許諾の全文です。',
      '使わない部分は、できあがったエンジンには残りません。',
      'エンジンそのものは Asteria の一部で、AGPL-3.0 です(同じフォルダの LICENSE)。',
      '「A OR B」と書いてあるものは、どちらの使用許諾でも使えます。[ ] の数字は、後ろに載せた全文の番号です。',
      '',
      f'■ 一覧({len(entries)} 個)',
      '',
  ]
  for entry in entries:
    numbers = ' '.join(f'[{n}]' for n in entry['numbers'])
    out += [f'・{entry["title"]}  {entry["license"]}  {numbers}', f'  {entry["url"]}']
  out += ['', f'■ 使用許諾と著作権の表示の全文({len(texts)} 個)', '']
  for item in texts.values():
    out += [LINE, f'[{item["number"]}]'] + [f'  {u}' for u in item['users']]
    out += [LINE, '', item['text'].strip('\n'), '']
  result = '\n'.join(line.rstrip() for line in '\n'.join(out).split('\n')) + '\n'
  home = os.path.expanduser('~')
  if home in result:
    sys.exit('出力に、ビルドした人のフォルダの名前が残っている')
  args.output.write_text(result, encoding='utf-8')
  print(f'Rust のライブラリ {len(entries)} 個、全文 {len(texts)} 個: {args.output}', file=sys.stderr)


if __name__ == '__main__':
  main()
