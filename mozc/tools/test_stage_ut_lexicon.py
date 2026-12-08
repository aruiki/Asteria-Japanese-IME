import unittest

from stage_ut_lexicon import COST_OFFSET, POS_ID, build


class BuildTest(unittest.TestCase):
    def test_keeps_only_new_pairs_with_fixed_pos_and_cost(self):
        mozc = [f"とうきょう\t{POS_ID}\t{POS_ID}\t5000\t東京", f"きょうと\t{POS_ID}\t{POS_ID}\t7000\t京都",
                "はし\t1851\t1851\t3000\t橋"]
        short = ["あおば\t1920\t1920\t9000\t青葉"]
        ut = ["とうきょう\t0000\t0000\t8000\t東京",  # Mozc にある
              "あおば\t0000\t0000\t8000\t青葉",  # 短文の語彙にある
              "きんむぎ\t0000\t0000\t8000\t金麦",
              "きんむぎ\t0000\t0000\t8000\t金麦",  # 重複
              "ばにつぁ\t0000\t0000\t8000\tバニツァ",
              "こわれた行",
              "あ" * 41 + "\t0000\t0000\t8000\t長すぎる"]
        rows, cost = build(ut, mozc, short)
        self.assertEqual(cost, 6000 + COST_OFFSET)  # 固有名詞・一般のコストの中央値(5000, 7000)+ 固定の加算
        self.assertEqual(rows, [f"きんむぎ\t{POS_ID}\t{POS_ID}\t{cost}\t金麦",
                                f"ばにつぁ\t{POS_ID}\t{POS_ID}\t{cost}\tバニツァ"])


if __name__ == "__main__":
    unittest.main()
