// ADR 0116 準拠の SwiftUI 5 ページ設定画面。
// - 余分なヘッダー帯を置かない (短い 1 語のページ題名のみ)
// - 塗るプライマリボタンは 1 画面に 1 つまで
// - スイッチの横に「オン / オフ」ラベルを置かない
// - アプリのアイコン・名前・版は「一般」の最下部に 1 つだけ配置
// - 虹色アクセントは選択中サイドバー項目・思考時間スライダー・オンのスイッチ・応援リンクのみ
#if os(macOS)
import AsteriaCore
import SwiftUI

private let asteriaAccent = Color(red: 0x58 / 255.0, green: 0x56 / 255.0, blue: 0xD6 / 255.0)
private let rainbowGradient = LinearGradient(
    colors: [
        Color(red: 0.25, green: 0.45, blue: 0.96),
        Color(red: 0.56, green: 0.30, blue: 0.92),
        Color(red: 0.88, green: 0.28, blue: 0.58),
        Color(red: 0.94, green: 0.52, blue: 0.20),
    ],
    startPoint: .leading,
    endPoint: .trailing
)

@MainActor
public final class SettingsViewModel: ObservableObject {
    public let model: SettingsModel
    @Published public var selectedPage: SettingsPage
    @Published public var searchText: String = ""
    @Published public var settings: AsteriaSettings

    public init(model: SettingsModel = SettingsModel()) {
        self.model = model
        self.settings = model.settings
        self.selectedPage = model.settings.lastPage
    }

    public func selectPage(_ page: SettingsPage) {
        selectedPage = page
        update { $0.lastPage = page }
    }

    public func update(_ transform: (inout AsteriaSettings) -> Void) {
        model.update(transform)
        settings = model.settings
    }

    public func resetToDefaults() {
        model.resetToDefaults()
        settings = model.settings
        selectedPage = settings.lastPage
    }
}

public struct SettingsView: View {
    @StateObject private var viewModel: SettingsViewModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(model: SettingsModel = SettingsModel()) {
        _viewModel = StateObject(wrappedValue: SettingsViewModel(model: model))
    }

    private var filteredPages: [SettingsPage] {
        let query = viewModel.searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return SettingsPage.allCases }
        return SettingsPage.allCases.filter { $0.title.localizedCaseInsensitiveContains(query) }
    }

    public var body: some View {
        NavigationSplitView {
            List(filteredPages, selection: Binding(
                get: { viewModel.selectedPage },
                set: { if let page = $0 { viewModel.selectPage(page) } }
            )) { page in
                HStack(spacing: 8) {
                    Image(systemName: page.systemImage)
                        .foregroundColor(viewModel.selectedPage == page ? .white : asteriaAccent)
                        .frame(width: 18)
                    Text(page.title)
                        .font(.system(size: 14))
                        .foregroundColor(viewModel.selectedPage == page ? .white : .primary)
                }
                .padding(.vertical, 4)
                .padding(.horizontal, 6)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(sidebarHighlight(for: page))
                .cornerRadius(6)
                .tag(page)
            }
            .searchable(text: $viewModel.searchText, placement: .sidebar, prompt: "設定を検索")
            .navigationSplitViewColumnWidth(min: 180, ideal: 200, max: 240)
        } detail: {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    Text(viewModel.selectedPage.title)
                        .font(.system(size: 24, weight: .semibold))
                        .padding(.bottom, 4)

                    pageContent(for: viewModel.selectedPage)
                }
                .frame(maxWidth: 620, alignment: .leading)
                .padding(24)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        .frame(minWidth: 760, idealWidth: 900, minHeight: 540, idealHeight: 720)
        .tint(asteriaAccent)
    }

    @ViewBuilder
    private func sidebarHighlight(for page: SettingsPage) -> some View {
        if viewModel.selectedPage == page {
            rainbowGradient
                .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: viewModel.selectedPage)
        } else {
            Color.clear
        }
    }

    @ViewBuilder
    private func pageContent(for page: SettingsPage) -> some View {
        switch page {
        case .home:
            homePage
        case .input:
            inputPage
        case .conversion:
            conversionPage
        case .dictionary:
            dictionaryPage
        case .general:
            generalPage
        }
    }

    private var homePage: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("AI 変換エンジンはローカルで動作し、入力内容を外部へ送信しません。")
                .font(.system(size: 14))
                .foregroundColor(.secondary)

            Divider()

            HStack {
                Text("思考時間")
                    .font(.system(size: 14))
                Spacer()
                Text("レベル \(viewModel.settings.thinkPreset)")
                    .font(.system(size: 14))
                    .foregroundColor(.secondary)
            }

            Link(destination: URL(string: "https://github.com/ikeikeikeda66/Asteria-Japanese-IME")!) {
                Text("応援する")
                    .font(.system(size: 14, weight: .medium))
                    .foregroundColor(.white)
                    .padding(.horizontal, 16)
                    .frame(height: 28)
                    .background(rainbowGradient)
                    .cornerRadius(6)
            }
            .buttonStyle(.plain)
        }
    }

    private var inputPage: some View {
        VStack(alignment: .leading, spacing: 16) {
            switchRow(
                title: "切り替えなし入力",
                isOn: Binding(
                    get: { viewModel.settings.switchlessInputEnabled },
                    set: { value in viewModel.update { $0.switchlessInputEnabled = value } }
                )
            )
            switchRow(
                title: "ライブ変換",
                isOn: Binding(
                    get: { viewModel.settings.liveConversionEnabled },
                    set: { value in viewModel.update { $0.liveConversionEnabled = value } }
                )
            )
            HStack {
                Text("句読点")
                    .font(.system(size: 14))
                Spacer()
                Picker("", selection: Binding(
                    get: { viewModel.settings.punctuationStyle },
                    set: { value in viewModel.update { $0.punctuationStyle = value } }
                )) {
                    Text("、。").tag("、。")
                    Text("，．").tag("，．")
                    Text("，。").tag("，。")
                }
                .labelsHidden()
                .frame(width: 120)
            }
        }
    }

    private var conversionPage: some View {
        VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text("思考時間")
                        .font(.system(size: 14, weight: .semibold))
                    Spacer()
                    Text("\(viewModel.settings.thinkPreset) / 8")
                        .font(.monospacedDigitSystemFont(ofSize: 13, weight: .regular))
                        .foregroundColor(.secondary)
                }
                RainbowSlider(
                    value: Binding(
                        get: { Double(viewModel.settings.thinkPreset) },
                        set: { value in viewModel.update { $0.thinkPreset = Int(value.rounded()) } }
                    ),
                    range: Double(AsteriaSettings.minThinkPreset)...Double(AsteriaSettings.maxThinkPreset)
                )
            }

            switchRow(
                title: "入力中の予測候補",
                isOn: Binding(
                    get: { viewModel.settings.showSuggestions },
                    set: { value in viewModel.update { $0.showSuggestions = value } }
                )
            )

            HStack {
                Text("未使用時のモデル解放")
                    .font(.system(size: 14))
                Spacer()
                Picker("", selection: Binding(
                    get: { viewModel.settings.idleUnloadSeconds },
                    set: { value in viewModel.update { $0.idleUnloadSeconds = value } }
                )) {
                    Text("解放しない").tag(0)
                    Text("60 秒").tag(60)
                    Text("300 秒").tag(300)
                }
                .labelsHidden()
                .frame(width: 140)
            }
        }
    }

    private var dictionaryPage: some View {
        VStack(alignment: .leading, spacing: 16) {
            switchRow(
                title: "確定履歴からの学習",
                isOn: Binding(
                    get: { viewModel.settings.userLearningEnabled },
                    set: { value in viewModel.update { $0.userLearningEnabled = value } }
                )
            )
            switchRow(
                title: "同梱の文脈辞書を使う",
                isOn: Binding(
                    get: { viewModel.settings.useContextDefaults },
                    set: { value in viewModel.update { $0.useContextDefaults = value } }
                )
            )
        }
    }

    private var generalPage: some View {
        VStack(alignment: .leading, spacing: 16) {
            switchRow(
                title: "ログイン時に起動",
                isOn: Binding(
                    get: { viewModel.settings.launchAtLogin },
                    set: { value in viewModel.update { $0.launchAtLogin = value } }
                )
            )
            switchRow(
                title: "新しい版の確認",
                isOn: Binding(
                    get: { viewModel.settings.checkForUpdates },
                    set: { value in viewModel.update { $0.checkForUpdates = value } }
                )
            )
            HStack {
                Text("候補一覧の行数")
                    .font(.system(size: 14))
                Spacer()
                Picker("", selection: Binding(
                    get: { viewModel.settings.candidatePageSize },
                    set: { value in viewModel.update { $0.candidatePageSize = value } }
                )) {
                    ForEach([5, 7, 9, 12, 15], id: \.self) { count in
                        Text("\(count) 行").tag(count)
                    }
                }
                .labelsHidden()
                .frame(width: 120)
            }

            Divider()
                .padding(.top, 8)

            // 取り返しのつかない操作は赤い文字で塗らない (ADR 0116)。
            Button("設定を初期値に戻す") {
                viewModel.resetToDefaults()
            }
            .buttonStyle(.plain)
            .foregroundColor(.red)
            .frame(height: 28)

            Spacer(minLength: 24)

            // ADR 0116: アプリのアイコン・名前・版は「一般」の最下部に 1 つだけ置く。
            HStack(spacing: 12) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 36, height: 36)
                    .cornerRadius(8)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Asteria")
                        .font(.system(size: 14, weight: .semibold))
                    Text("バージョン \(appVersionString)")
                        .font(.system(size: 12))
                        .foregroundColor(.secondary)
                }
            }
            .padding(.top, 8)
        }
    }

    /// ADR 0116: スイッチ横に「オン」「オフ」のテキストを置かない。
    private func switchRow(title: String, isOn: Binding<Bool>) -> some View {
        HStack {
            Text(title)
                .font(.system(size: 14))
            Spacer()
            AsteriaRainbowToggle(isOn: isOn, reduceMotion: reduceMotion)
        }
    }

    private var appVersionString: String {
        let short = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.1.0"
        let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "1"
        return "\(short) (\(build))"
    }
}

private struct AsteriaRainbowToggle: View {
    @Binding var isOn: Bool
    let reduceMotion: Bool

    var body: some View {
        Button {
            if reduceMotion {
                isOn.toggle()
            } else {
                withAnimation(.easeInOut(duration: 0.16)) {
                    isOn.toggle()
                }
            }
        } label: {
            ZStack(alignment: isOn ? .trailing : .leading) {
                Capsule()
                    .fill(isOn ? AnyShapeStyle(LinearGradient(colors: [.blue, .purple], startPoint: .leading, endPoint: .trailing)) : AnyShapeStyle(Color.secondary.opacity(0.28)))
                    .frame(width: 38, height: 22)
                Circle()
                    .fill(Color.white)
                    .shadow(radius: 1, y: 0.5)
                    .frame(width: 18, height: 18)
                    .padding(2)
            }
        }
        .buttonStyle(.plain)
        .accessibilityRole(.switch)
        .accessibilityValue(isOn ? "オン" : "オフ")
    }
}

private struct RainbowSlider: View {
    @Binding var value: Double
    let range: ClosedRange<Double>

    var body: some View {
        ZStack(alignment: .leading) {
            Capsule()
                .fill(Color.secondary.opacity(0.2))
                .frame(height: 6)
            GeometryReader { geo in
                let progress = CGFloat((value - range.lowerBound) / (range.upperBound - range.lowerBound))
                Capsule()
                    .fill(rainbowGradient)
                    .frame(width: max(6, geo.size.width * progress), height: 6)
                    .frame(maxHeight: .infinity, alignment: .center)
            }
            .frame(height: 20)
            Slider(value: $value, in: range, step: 1)
                .tint(.clear)
        }
        .frame(height: 24)
    }
}
#endif
