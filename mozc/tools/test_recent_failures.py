import base64
import json
import unittest

from recent_failures import merge, parse_record


def b64(s):
    return base64.b64encode(s.encode("utf-8")).decode("ascii")


class RecentFailuresTest(unittest.TestCase):
    def test_parses_server_record_and_skips_broken_lines(self):
        text = ("# asteria-recent-conversions v1\n"
                f"2026-12-08T10:00:00+0900\t0\t{b64('ひょうけつ')}\t{b64('氷結')}\t{b64('')}\t{b64('票決')}\t{b64('氷結')}\n"
                f"2026-12-08T10:01:00+0900\t1\t!!broken!!\t{b64('語')}\t\n")
        entries = parse_record(text)
        self.assertEqual(len(entries), 1)
        self.assertEqual(entries[0]["reading"], "ひょうけつ")
        self.assertFalse(entries[0]["first_kept"])
        self.assertEqual(entries[0]["candidates"], ["票決", "氷結"])

    def test_parses_exported_json(self):
        text = json.dumps({"version": 1, "entries": [
            {"time": "t", "firstKept": True, "reading": "あ", "committed": "亜", "preceding": "", "candidates": []}]})
        self.assertEqual(parse_record(text)[0]["committed"], "亜")

    def test_merge_keeps_only_corrected_and_deduplicates(self):
        entries = [
            {"time": "t1", "first_kept": False, "reading": "ひょうけつ", "committed": "氷結", "preceding": "", "candidates": ["票決"]},
            {"time": "t2", "first_kept": True, "reading": "きょう", "committed": "今日", "preceding": "", "candidates": []},
            {"time": "t3", "first_kept": False, "reading": "ひょうけつ", "committed": "氷結", "preceding": "", "candidates": []},
        ]
        existing = []
        self.assertEqual(merge(existing, entries), 1)
        self.assertEqual(existing[0]["index"], "local-0001")
        self.assertEqual(existing[0]["expected_output"], ["氷結"])
        # 2 回目は前の一覧に足す(同じものは足さない)。
        more = [{"time": "t4", "first_kept": False, "reading": "はれかぜ", "committed": "晴れ風", "preceding": "", "candidates": []}]
        self.assertEqual(merge(existing, entries + more), 1)
        self.assertEqual([q["index"] for q in existing], ["local-0001", "local-0002"])
        self.assertEqual(merge(existing, entries, include_kept=True), 1)

    def test_context_is_last_line_without_tabs(self):
        existing = []
        entries = [{"time": "t", "first_kept": False, "reading": "あめ", "committed": "雨",
                    "preceding": "一行目\n今日は\tくもり\n", "candidates": []}]
        merge(existing, entries)
        self.assertEqual(existing[0]["context_text"], "今日は くもり")


if __name__ == "__main__":
    unittest.main()
