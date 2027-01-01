# README の絵を readme-images.html から作り直す。使い方: python docs/images/readme/render.py [絵の名前 ...]
# Chrome と、Python の playwright・Pillow が要る。字(Zen Kaku Gothic New)は Google Fonts から読む。
import sys
from pathlib import Path

from PIL import Image
from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
BOTH = ('light', 'dark')
# 絵の名前と、作る配色。1 つだけのものは、どちらの配色の README でも同じ絵を使う。
PANELS = {'hero': BOTH, 'cards': BOTH, 'scatter': BOTH, 'bars': BOTH, 'both': ('light',), 'mistake': BOTH,
          'settings': BOTH, 'button': ('light',)}


def main():
  names = sys.argv[1:] or list(PANELS)
  with sync_playwright() as p:
    browser = p.chromium.launch(channel='chrome')
    page = browser.new_context(viewport={'width': 840, 'height': 900}, device_scale_factor=2).new_page()
    for name in names:
      for theme in PANELS[name]:
        page.goto(f'{(HERE / "readme-images.html").as_uri()}?p={name}&t={theme}')
        page.wait_for_load_state('networkidle')
        page.evaluate('document.fonts.ready')
        states = page.evaluate('[...document.fonts].map((f) => f.status)')
        has_text = page.locator(f'#{name}').inner_text().strip()
        if has_text and ('loaded' not in states or 'error' in states or 'loading' in states):
          raise SystemExit('字(Zen Kaku Gothic New)を読めなかった')
        out = HERE / (f'{name}-{theme}.png' if len(PANELS[name]) > 1 else f'{name}.png')
        page.locator(f'#{name}').screenshot(path=out, omit_background=True)
        Image.open(out).save(out, optimize=True)
        print(out.name, Image.open(out).size, f'{out.stat().st_size // 1024} KB')
    browser.close()


if __name__ == '__main__':
  main()
