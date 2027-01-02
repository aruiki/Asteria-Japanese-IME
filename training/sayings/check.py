"""言い回しの辞書(crates/asteria-engine/src/sayings.txt)が、ふつうの文の書き方と合うかを数える。

  python -X utf8 training/sayings/check.py <読みと文の組の JSONL…>

組は {"input": 読み, "output": 文} を 1 行に 1 つ。zenz-v2.5-dataset(docs/licenses.md)の一部を手元に置いて使い、Git には入れない。
読みが辞書にある文を全部見て、辞書の書き方がどれも文に無いものを「違う」と数える。語の切れ目は見ないので、
「違う」には別の言葉の一部(給湯器をつけて)も入る。出てきた文を読んで、辞書の行を残すか、狭めるか、消すかを決める。
"""
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

SAYINGS = Path(__file__).resolve().parents[2] / "crates" / "asteria-engine" / "src" / "sayings.txt"
HIRAGANA = {code + 0x60: code for code in range(0x3041, 0x3097)}


def parse(text: str) -> dict[str, list[str]]:
    """読み → 正しい書き方。手がかりのある行は、かなのままでも正しい。"""
    entries = {}
    for line in text.splitlines():
        if not line or line.startswith("#"):
            continue
        reading, written = line.split("\t")
        target = reading[reading.index("[") + 1:reading.index("]")]
        kana = [] if reading == f"[{target}]" else [target]
        entries[reading.replace("[", "").replace("]", "")] = written.split(" ") + kana
    return entries


def count(entries: dict[str, list[str]], pairs) -> tuple[Counter, dict[str, list[str]]]:
    found = re.compile("|".join(sorted(map(re.escape, entries), key=len, reverse=True)))
    counts, different = Counter(), defaultdict(list)
    for reading, text in pairs:
        reading = reading.translate(HIRAGANA)
        if not found.search(reading):
            continue
        for entry, written in entries.items():
            at = reading.find(entry)
            if at < 0:
                continue
            same = any(w in text for w in written)
            counts[entry, same] += 1
            if not same:
                near = at * len(text) // len(reading)
                different[entry].append(text[max(0, near - 9):near + 13])
    return counts, different


def read(paths):
    for path in paths:
        for line in Path(path).read_bytes().split(b"\n"):
            # 切り出したファイルの、初めと終わりの行は途中で切れている。
            try:
                pair = json.loads(line)
            except ValueError:
                continue
            yield pair["input"], pair["output"]


def main() -> None:
    entries = parse(SAYINGS.read_text(encoding="utf-8"))
    counts, different = count(entries, read(sys.argv[1:]))
    for entry, texts in different.items():
        print(f"{entry} → {entries[entry][0]}: 合う {counts[entry, True]}、違う {counts[entry, False]}", texts[:5])
    absent = [e for e in entries if not counts[e, True] and not counts[e, False]]
    print(f"合う {sum(n for (_, same), n in counts.items() if same)}、"
          f"違う {sum(n for (_, same), n in counts.items() if not same)}、文に出てこない行 {len(absent)}")


if __name__ == "__main__":
    main()
