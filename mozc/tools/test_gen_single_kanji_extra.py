import collections
import unittest

from gen_single_kanji_extra import base_of, build, old_kana, targets


def unihan(**fields):
    out = collections.defaultdict(dict)
    out.update(fields)
    return out


class ExtraKanjiTest(unittest.TestCase):
    def test_targets_are_outside_jis_level_1_and_2(self):
        got = targets()
        self.assertTrue(set("桒𠮷髙濵栁圡㐂") <= got)
        self.assertFalse(set("桑吉高亜龠あA") & got)

    def test_drops_old_kana(self):
        self.assertTrue(all(map(old_kana, ("くわう", "せふ", "ゐ", "こゑ"))))
        self.assertFalse(any(map(old_kana, ("くわ", "こう", "よし"))))

    def test_uses_only_known_readings_and_keeps_existing_characters(self):
        data = unihan(kJapanese={"桒": "ソウ くわ めずらしいよみ", "濵": "ヒン はま", "唵": "ナイヨミ"})
        text, variants, _ = build(["そう\t桑", "くわ\t桑", "はま\t浜濵"], "", data)
        rows = dict(line.split("\t") for line in text.splitlines())
        self.assertIn("桒", rows["くわ"])
        self.assertIn("桒", rows["そう"])
        self.assertNotIn("めずらしいよみ", rows)
        self.assertNotIn("濵", rows.get("はま", ""))  # もうある字は足さない
        self.assertEqual(rows["ないよみ"], "唵")  # 知っている読みが 1 つもない字は、短い読みを 1 つ使う
        self.assertIn("桒\t桑", variants)

    def test_base_needs_a_shared_reading_and_one_answer(self):
        data = unihan(kJapanese={"咩": "ミ", "哶": "ミ", "喆": "テツ", "哲": "テツ", "二": "ニ"},
                      kSemanticVariant={"喆": "U+54F2<kLau", "咩": "U+4E8C"})
        self.assertEqual(base_of("喆", data), "哲")
        self.assertIsNone(base_of("咩", data))
        self.assertEqual(base_of("𠮷", data), "吉")


if __name__ == "__main__":
    unittest.main()
