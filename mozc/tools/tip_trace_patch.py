"""TIP がキーをどう受け渡したかを書く記録を差し込む(試すための枝でだけ使う。製品には入れない)。

  python -X utf8 mozc/tools/tip_trace_patch.py <mozc-src/src>

書く先は %USERPROFILE%/AppData/LocalLow/Asteria/tip-trace.txt。
"""
import sys
from pathlib import Path

TIP = Path(sys.argv[1]) / "win32" / "tip"


def edit(name, *pairs):
    path = TIP / name
    text = path.read_bytes().decode("utf-8")
    crlf = "\r\n" in text
    text = text.replace("\r\n", "\n")
    for old, new in pairs:
        assert text.count(old) == 1, (name, text.count(old), old[:80])
        text = text.replace(old, new)
    path.write_bytes((text.replace("\n", "\r\n") if crlf else text).encode("utf-8"))
    print("差し込んだ:", name)


TRACE = r'''
#include <cstdarg>
#include <cstdio>
static void TipTrace(const char* format, ...) {
  char text[400];
  va_list args;
  va_start(args, format);
  const int n = vsnprintf(text, sizeof(text), format, args);
  va_end(args);
  wchar_t path[MAX_PATH], exe[MAX_PATH];
  if (n <= 0 || ::ExpandEnvironmentStringsW(L"%USERPROFILE%\\AppData\\LocalLow\\Asteria\\tip-trace.txt", path, MAX_PATH) == 0) return;
  ::GetModuleFileNameW(nullptr, exe, MAX_PATH);
  const wchar_t* name = wcsrchr(exe, L'\\');
  char line[600];
  const int m = snprintf(line, sizeof(line), "%llu\t%ls\t%lu\t%s\r\n", ::GetTickCount64(), name ? name + 1 : exe, ::GetCurrentThreadId(), text);
  HANDLE f = ::CreateFileW(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (f == INVALID_HANDLE_VALUE) return;
  DWORD written = 0;
  if (m > 0) ::WriteFile(f, line, static_cast<DWORD>(strlen(line)), &written, nullptr);
  ::CloseHandle(f);
}
'''

edit(
    "tip_keyevent_handler.cc",
    ("namespace mozc {\nnamespace win32 {\nnamespace tsf {\n", TRACE + "\nnamespace mozc {\nnamespace win32 {\nnamespace tsf {\n"),
    ("  // Asteria: 確定を待つ間に押された、アプリに渡すキー(確定してすぐの Enter など)。先に確定を済ませ、調べ直す。\n",
     '  TipTrace("test vk=%02X down=%d open=%d ok=%d eat=%d callback=%d", static_cast<int>(wparam), is_key_down, open,\n'
     "           result.succeeded, result.should_be_eaten,\n"
     "           static_cast<int>(temporal_output.callback().session_command().type()));\n"
     "  // Asteria: 確定を待つ間に押された、アプリに渡すキー(確定してすぐの Enter など)。先に確定を済ませ、調べ直す。\n"),
    ("  // ここで同期の編集を許さないアプリでは、必ず許される OnKey で済ませる。\n",
     '  if (commit_first) TipTrace("test finish=%d eat=%d", static_cast<int>(finish), result.should_be_eaten);\n'
     "  // ここで同期の編集を許さないアプリでは、必ず許される OnKey で済ませる。\n"),
    ("      if (commit_first &&\n          TipEditSession::KotoriFinishCommitSync(",
     '      if (!tested || commit_first) TipTrace("key vk=%02X tested=%d commit_first=%d emulated=%d", static_cast<int>(wparam), tested,\n'
     "               commit_first, TipTransitoryExtension::KotoriIsEmulated(context));\n"
     "      if (commit_first &&\n          TipEditSession::KotoriFinishCommitSync("),
    ("    return pass_key_later && text_service->KotoriPassKeyLater(wparam, lparam);\n",
     "    const bool passed = pass_key_later && text_service->KotoriPassKeyLater(wparam, lparam);\n"
     '    if (pass_key_later) TipTrace("pass vk=%02X later=%d", static_cast<int>(wparam), passed);\n'
     "    return passed;\n"),
    ("    mozc_context->set_preceding_text(WideToUtf8(info.preceding_text));\n",
     "    mozc_context->set_preceding_text(WideToUtf8(info.preceding_text));\n"
     "    std::string tail = mozc_context->preceding_text();\n"
     "    size_t from = tail.size() > 36 ? tail.size() - 36 : 0;\n"
     "    while (from < tail.size() && (tail[from] & 0xC0) == 0x80) ++from;\n"
     "    tail = tail.substr(from);\n"
     "    for (char& c : tail) if (c == '\\r' || c == '\\n') c = '/';\n"
     '    TipTrace("context before=[%s]", tail.c_str());\n'),
    ("  // TSF spec guarantees that key event handling can always be a synchronous\n",
     '  TipTrace("key vk=%02X down=%d open=%d consumed=%d result=%d preedit=%d callback=%d ignore=%d", static_cast<int>(wparam),\n'
     "           is_key_down, open, temporal_output.consumed(), temporal_output.has_result(), temporal_output.has_preedit(),\n"
     "           static_cast<int>(temporal_output.callback().session_command().type()), ignore_this_keyevent);\n"
     "  // TSF spec guarantees that key event handling can always be a synchronous\n"),
)
edit(
    "tip_edit_session.cc",
    ("namespace mozc {\nnamespace win32 {\nnamespace tsf {\n", TRACE + "\nnamespace mozc {\nnamespace win32 {\nnamespace tsf {\n"),
    ("  if (FAILED(hr) || edit_session_result == TF_E_SYNCHRONOUS) {\n    return KotoriFinishCommit::kRefused;\n",
     '  TipTrace("finish hr=%08lX session=%08lX finished=%d", hr, edit_session_result, finished);\n'
     "  if (FAILED(hr) || edit_session_result == TF_E_SYNCHRONOUS) {\n    return KotoriFinishCommit::kRefused;\n"),
    ("    thread_context->set_use_async_lock_in_key_handler(true);\n",
     '    TipTrace("この後は同期の編集をあきらめる mode=%d", static_cast<int>(mode));\n'
     "    thread_context->set_use_async_lock_in_key_handler(true);\n"),
    ("    if (!output.consumed()) {\n      return S_OK;\n    }\n    KotoriHandleRefreshCallback(text_service_.get(), context_.get(), output);\n    return TipEditSessionImpl::UpdateContext(\n",
     '    TipTrace("refresh consumed=%d result=%d callback=%d", output.consumed(), output.has_result(),\n'
     "             static_cast<int>(output.callback().session_command().type()));\n"
     "    if (!output.consumed()) {\n      return S_OK;\n    }\n    KotoriHandleRefreshCallback(text_service_.get(), context_.get(), output);\n    return TipEditSessionImpl::UpdateContext(\n"),
)
