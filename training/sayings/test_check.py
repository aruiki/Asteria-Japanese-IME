import unittest

import check


class CheckTest(unittest.TestCase):
    def test_every_line_can_be_read(self):
        text = check.SAYINGS.read_text(encoding="utf-8")
        readings = [line.split("\t")[0] for line in text.splitlines() if line and not line.startswith("#")]
        self.assertEqual(len(set(readings)), len(readings), "同じ読みの行が 2 つある")
        self.assertTrue(all(reading.count("[") == reading.count("]") == 1 for reading in readings))
        self.assertTrue(all(all(written) for written in check.parse(text).values()), "書き方のない行がある")

    def test_counts_texts_that_differ(self):
        entries = check.parse("[はし]をわた\t橋\n")
        counts, different = check.count(entries, [
            ("ハシヲワタル", "橋を渡る"), ("ハシヲワタル", "はしを渡る"), ("ハシヲワタス", "箸を渡す"), ("アメ", "雨")])
        self.assertEqual((counts["はしをわた", True], counts["はしをわた", False]), (2, 1))
        self.assertEqual(different["はしをわた"], ["箸を渡す"])


if __name__ == "__main__":
    unittest.main()
