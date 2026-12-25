import unittest
import urllib.error
from unittest import mock

import retry_open


def http_error(code):
    return urllib.error.HTTPError("https://example.test/a", code, "x", {}, None)


class RetryOpenTest(unittest.TestCase):
    def call(self, results):
        with mock.patch("urllib.request.urlopen", side_effect=results) as opened, \
                mock.patch("time.sleep") as slept, mock.patch("sys.stderr"):
            try:
                return retry_open.retry_open("https://example.test/a", 5), opened.call_count, slept.call_count
            except Exception as error:  # noqa: BLE001 失敗の種類を呼び出し元で見る
                return error, opened.call_count, slept.call_count

    def test_retries_while_busy(self):
        self.assertEqual(self.call([http_error(503), urllib.error.URLError("reset"), TimeoutError(), "ok"]), ("ok", 4, 3))

    def test_missing_file_fails_at_once(self):
        error, opened, slept = self.call([http_error(404)])
        self.assertEqual((error.code, opened, slept), (404, 1, 0))

    def test_gives_up(self):
        tries = len(retry_open.WAITS) + 1
        error, opened, slept = self.call([http_error(503)] * tries)
        self.assertEqual((error.code, opened, slept), (503, tries, tries - 1))


if __name__ == "__main__":
    unittest.main()
