"""ビルドの材料を受け取るときの、やり直しつきの urlopen。

raw.githubusercontent.com は混むと 503(Backend.max_conn reached)を返す。1 回で諦めると、公開のビルドが始めの数分で止まる
(2026-12-25〜26 に 4 回)。混雑や一時的な切断だけを、間を空けてやり直す。404 などはすぐ失敗させる。
受け取った中身の SHA-256 は、これまでどおり呼び出し元が確かめる。
"""
import sys
import time
import urllib.error
import urllib.request

WAITS = (2, 5, 10, 20, 30, 45, 60)  # 秒。合わせて 3 分ほど
TEMPORARY = (429, 500, 502, 503, 504)


def retry_open(request, timeout):
    """urllib.request.urlopen と同じものを返す。"""
    for wait in (*WAITS, None):
        try:
            return urllib.request.urlopen(request, timeout=timeout)
        except urllib.error.HTTPError as error:
            if wait is None or error.code not in TEMPORARY:
                raise
            reason = f"HTTP {error.code}"
        except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
            if wait is None:
                raise
            reason = str(error)
        print(f"受け取れない({reason})。{wait} 秒待ってやり直す", file=sys.stderr, flush=True)
        time.sleep(wait)
