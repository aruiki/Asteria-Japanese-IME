import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
try:
    from lenient_score import classify
except ImportError:
    classify = None


@unittest.skipIf(classify is None, "SudachiPy がない")
class ClassifyTest(unittest.TestCase):
    def check(self, kind, top1, want):
        self.assertEqual(classify(top1, [want]), kind, f"{top1} | {want}")

    def test_kana_or_kanji_is_notation(self):
        self.check("notation", "何で転職しようと思ったんですか？", "なんで転職しようと思ったんですか？")
        self.check("notation", "私若い頃は、", "わたし若い頃は、")
        self.check("notation", "釘で打つのとまた違う", "釘でうつのとまた違う")
        self.check("notation", "蒲焼が出てきます。", "かば焼きがでてきます。")

    def test_width_and_free_variants_are_notation(self):
        self.check("notation", "１２位の歌手と称えられた", "12位の歌手と讃えられた")
        self.check("notation", "車両が停まっていた", "車両が止まっていた")

    def test_homophones_are_meaning(self):
        for top1, want in [("ちょっと高温なんですよ", "ちょっと高音なんですよ"), ("ご飯を焚く", "ご飯を炊く"),
                           ("体重を計る", "体重を測る"), ("薬が利く", "薬が効く"), ("昨日買った橋で", "昨日買った箸で"),
                           ("開放感がある", "解放感がある")]:
            self.check("meaning", top1, want)

    def test_particle_written_in_kanji_is_meaning(self):
        self.check("meaning", "電気を消して寝", "電気を消してね")

    def test_different_reading_is_meaning(self):
        self.check("meaning", "この後海に行きます。", "この後買いに行きます。")


if __name__ == "__main__":
    unittest.main()
