// swift-tools-version: 5.9
// Asteria 日本語入力 macOS InputMethodKit フロントエンド

import PackageDescription

let package = Package(
    name: "Asteria",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .library(
            name: "AsteriaCore",
            targets: ["AsteriaCore"]
        ),
        .executable(
            name: "Asteria",
            targets: ["AsteriaApp"]
        ),
    ],
    targets: [
        // AppKit / InputMethodKit 非依存の純粋 Swift ライブラリ。
        // 状態機械・ローマ字変換・共通型・設定モデルを Linux Swift でもテスト可能にする。
        .target(
            name: "AsteriaCore",
            path: "Sources/AsteriaCore"
        ),
        // macOS InputMethodKit アプリ本体。
        .executableTarget(
            name: "AsteriaApp",
            dependencies: ["AsteriaCore"],
            path: "Sources/AsteriaApp",
            linkerSettings: [
                .linkedFramework("AppKit", .when(platforms: [.macOS])),
                .linkedFramework("InputMethodKit", .when(platforms: [.macOS])),
                .linkedFramework("SwiftUI", .when(platforms: [.macOS])),
            ]
        ),
        .testTarget(
            name: "AsteriaCoreTests",
            dependencies: ["AsteriaCore"],
            path: "Tests/AsteriaCoreTests"
        ),
    ]
)
