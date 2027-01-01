import unittest

from stage_ut_lexicon import (COST_OFFSET, POS_ID, SURNAME_ID, SURNAME_VARIANT_OFFSET, build,
                              WORD_ADDITIONS, WORD_ID, read_additions, surname_variants)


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


    def test_appends_hand_additions_after_ut_without_duplicates(self):
        mozc = [f"とうきょう\t{POS_ID}\t{POS_ID}\t5000\t東京"]
        additions = read_additions(["# 説明", "", "あおにしき\t安青錦\t#295", "とうきょう\t東京\tMozc にある",
                                    "きんむぎ\t金麦\tUT にもある"])
        rows, cost = build(["きんむぎ\t0000\t0000\t8000\t金麦"], mozc, [], additions)
        self.assertEqual(rows, [f"きんむぎ\t{POS_ID}\t{POS_ID}\t{cost}\t金麦",
                                f"あおにしき\t{POS_ID}\t{POS_ID}\t{cost}\t安青錦"])

    def test_rejects_malformed_addition(self):
        with self.assertRaises(ValueError):
            read_additions(["あおにしき"])

    def test_appends_general_words_with_noun_pos(self):
        mozc = [f"とうきょう\t{POS_ID}\t{POS_ID}\t5000\t東京", f"せいけん\t{WORD_ID}\t{WORD_ID}\t4000\t政権"]
        words = read_additions(["せいけん\t精検\t検診", "せいけん\t政権\tMozc にある"])
        rows, cost = build([], mozc, [], (), words)
        self.assertEqual(rows, [f"せいけん\t{WORD_ID}\t{WORD_ID}\t{cost}\t精検"])

    def test_counters_take_the_pos_and_cost_of_counters(self):
        mozc = [f"とうきょう\t{POS_ID}\t{POS_ID}\t5000\t東京", "にわ\t2046\t2011\t5200\t二話",
                "にわ\t2046\t2011\t7000\t二把", "さんわ\t2046\t2011\t5400\t三話"]
        words = read_additions(["にわ\t二羽\t数え方", "にわ\t二話\t数え方"])
        rows, _ = build([], mozc, [], (), words)
        self.assertEqual(rows, ["にわ\t2046\t2011\t5400\t二羽"])

    def test_word_list_is_well_formed(self):
        lines = WORD_ADDITIONS.read_text(encoding="utf-8").splitlines()
        pairs = [tuple(x.split("\t")[:2]) for x in lines if x and not x.startswith("#")]
        self.assertEqual(len(pairs), len(set(pairs)))
        self.assertEqual(len(pairs), len(read_additions(lines)))
        self.assertTrue(all(all("ぁ" <= c <= "ん" or c == "ー" for c in r) for r, _ in pairs))

    def test_adds_variants_of_common_surnames_only(self):
        mozc = [f"とうきょう\t{POS_ID}\t{POS_ID}\t5000\t東京",
                f"よしだ\t{SURNAME_ID}\t{SURNAME_ID}\t3076\t吉田", "よしだ\t1924\t1924\t4670\t吉田",
                f"たかはし\t{SURNAME_ID}\t{SURNAME_ID}\t2927\t高橋", f"たかはし\t{SURNAME_ID}\t{SURNAME_ID}\t3856\t髙橋",
                f"よこはま\t{SURNAME_ID}\t{SURNAME_ID}\t4500\t横浜", "よこはま\t1924\t1924\t2700\t横浜",  # 地名
                f"めずらし\t{SURNAME_ID}\t{SURNAME_ID}\t9000\t吉珍"]  # まれな名字
        self.assertEqual({s for _, _, s in surname_variants(mozc)}, {"𠮷田", "髙橋", "高槗", "髙槗"})
        rows, _ = build([], mozc, [])
        self.assertIn(f"よしだ\t{SURNAME_ID}\t{SURNAME_ID}\t{3076 + SURNAME_VARIANT_OFFSET}\t𠮷田", rows)
        self.assertFalse([r for r in rows if r.endswith("\t髙橋")])  # Mozc にある

if __name__ == "__main__":
    unittest.main()
