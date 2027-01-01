// Asteria macOS InputMethodKit アプリのエントリポイント。
// 単一プロセスで EngineBridge (libasteria_engine_ffi.dylib) をバックグラウンド起動し、
// 外部サーバープロセスや IPC を介さずに直接変換を行う。
#if os(macOS)
import AppKit
import InputMethodKit

private let defaultConnectionName = "Asteria_Japanese_Connection"

let bundle = Bundle.main
let connectionName = (bundle.object(forInfoDictionaryKey: "InputMethodConnectionName") as? String)
    ?? defaultConnectionName
let bundleIdentifier = bundle.bundleIdentifier ?? "com.asteria.inputmethod.Japanese"

// IMKServer はプロセス生存期間中ずっと保持する。
guard let server = IMKServer(name: connectionName, bundleIdentifier: bundleIdentifier) else {
    fputs("Asteria: IMKServer の初期化に失敗しました (connection=\(connectionName))\n", stderr)
    exit(1)
}
_ = server

// 起動時にインプロセスエンジンを非同期でウォームアップする (UI 起動はブロックしない)。
DispatchQueue.global(qos: .utility).async {
    EngineBridge.shared?.warmUp()
}

let application = NSApplication.shared
application.setActivationPolicy(.accessory)
application.run()
#else
// 非 macOS 環境でのビルド互換スタブ。
import Foundation
print("Asteria macOS InputMethodKit app requires macOS.")
#endif
