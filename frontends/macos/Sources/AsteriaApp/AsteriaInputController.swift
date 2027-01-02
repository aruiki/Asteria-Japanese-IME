// IMKInputController サブクラス。
// RomajiConverter / InputStateMachine / EngineBridge (libasteria_engine_ffi.dylib) /
// CandidatePanelController を単一プロセス内で直接接続し、
// ADR 0067 に沿った AI ファーストな入力・変換体験を提供する。
#if os(macOS)
import AppKit
import AsteriaCore
import InputMethodKit

@objc(AsteriaInputController)
public final class AsteriaInputController: IMKInputController, CandidatePanelDelegate {
    private var stateMachine = InputStateMachine()
    private var romajiConverter = RomajiConverter()
    private let candidatePanel = CandidatePanelController()
    private let settingsModel = SettingsModel()
    private let engineBridge: EngineBridge?
    private var timeoutTimer: Timer?
    private var currentCandidates: [Candidate] = []
    private var currentClient: Any?
    private var lastConversionReading: String = ""
    private var lastConversionLeftContext: String = ""
    private var lastFirstCandidate: String = ""
    private let workerQueue = DispatchQueue(label: "com.asteria.inputmethod.worker", qos: .userInteractive)
    private var waitingPanelWorkItem: DispatchWorkItem?
    private var prefetchWorkItem: DispatchWorkItem?
    private var prefetchGeneration: UInt64 = 0
    private var prefetchedCache: (reading: String, leftContext: String, candidates: [Candidate])?
    private var keyStrokes: [EngineKeyStroke] = []

    /// 「思考中...」パネルを出すまでの遅延秒数 (ADR 0122 準拠)。
    private static let waitingPanelDelaySeconds: TimeInterval = 0.6
    /// 打鍵が止まった後に裏で先回り変換を開始するまでの待機秒数。
    private static let prefetchDelaySeconds: TimeInterval = 0.12

    public override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        self.engineBridge = EngineBridge.shared
        super.init(server: server, delegate: delegate, client: inputClient)
        candidatePanel.delegate = self
        candidatePanel.setPageSize(settingsModel.settings.candidatePageSize)
        currentClient = inputClient
    }

    deinit {
        timeoutTimer?.invalidate()
        waitingPanelWorkItem?.cancel()
        prefetchWorkItem?.cancel()
    }

    // MARK: - IMKStateSetting

    public override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        currentClient = sender
        candidatePanel.setPageSize(settingsModel.settings.candidatePageSize)
        refreshContext(from: sender)
        let settings = settingsModel.settings
        if let bridge = engineBridge {
            workerQueue.async {
                bridge.warmUp(settings: settings)
            }
        }
    }

    public override func deactivateServer(_ sender: Any!) {
        timeoutTimer?.invalidate()
        timeoutTimer = nil
        romajiConverter.reset()
        clearLearningContext()
        let actions = stateMachine.deactivate()
        apply(actions, client: sender ?? currentClient)
        currentClient = nil
        super.deactivateServer(sender)
    }

    /// 英数 / かな などの入力ソース切替 (`TISInputSource` ID)。
    public override func setValue(_ value: Any!, forTag tag: Int, client sender: Any!) {
        if let modeID = value as? String {
            let newMode: InputMode = modeID.hasSuffix(".Roman") ? .direct : .hiragana
            if newMode == .direct {
                flushRomajiIntoStateMachine(client: sender ?? currentClient)
            }
            let actions = stateMachine.setMode(newMode)
            apply(actions, client: sender ?? currentClient)
        }
        super.setValue(value, forTag: tag, client: sender)
    }

    // MARK: - IMKServerInput

    public override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event else { return false }
        currentClient = sender

        guard event.type == .keyDown else {
            return false
        }

        // Ctrl / Command 併用のショートカットはアプリ側へ渡す。
        let flags = event.modifierFlags
        if flags.contains(.command) || flags.contains(.control) {
            return false
        }

        if case .idle = stateMachine.phase {
            refreshContext(from: sender)
        }

        let now = ProcessInfo.processInfo.systemUptime
        guard let keyEvent = translateKeyEvent(event) else {
            return false
        }

        // かな入力中のローマ字合成は InputStateMachine の前段で即時に処理する。
        if stateMachine.mode != .direct {
            switch keyEvent {
            case .character(let rawChars):
                let cgShift = CGEventSource.flagsState(.combinedSessionState).contains(.maskShift)
                let shiftHeld = flags.contains(.shift) || cgShift
                let chars: String
                if shiftHeld,
                   rawChars.count == 1,
                   let scalar = rawChars.unicodeScalars.first,
                   (0x61...0x7A).contains(scalar.value) {
                    chars = rawChars.uppercased()
                } else {
                    chars = rawChars
                }
                if shiftHeld {
                    let isUpper = rawChars.unicodeScalars.first.map { (0x41...0x5A).contains($0.value) } ?? false
                    EngineBridge.log("key: shiftHeld=true evShift=\(flags.contains(.shift)) cgShift=\(cgShift) rawIsUpper=\(isUpper) outIsUpper=\(chars.unicodeScalars.first.map { (0x41...0x5A).contains($0.value) } ?? false)")
                }
                let timeMs = UInt64(max(0, now * 1000))
                if isIdleOrComposing {
                    keyStrokes.append(EngineKeyStroke(key: chars, timeMs: timeMs))
                    let emitted = romajiConverter.feed(chars)
                    if !emitted.isEmpty {
                        let actions = stateMachine.handle(.character(emitted), now: now)
                        apply(actions, client: sender)
                    }
                    updateComposingPreedit(client: sender)
                    return true
                } else {
                    // 変換中・AI待ち中に続けて打った文字(句読点 `.` → `。` や次のローマ字)も
                    // RomajiConverter を通して確定後に入力する。
                    romajiConverter.reset()
                    keyStrokes = [EngineKeyStroke(key: chars, timeMs: timeMs)]
                    let emitted = romajiConverter.feed(chars)
                    if !emitted.isEmpty {
                        let actions = stateMachine.handle(.character(emitted), now: now)
                        apply(actions, client: sender)
                    } else {
                        let actions = stateMachine.handle(.enter, now: now)
                        apply(actions, client: sender)
                    }
                    if !romajiConverter.pending.isEmpty {
                        updateComposingPreedit(client: sender)
                    }
                    return true
                }

            case .backspace:
                if isIdleOrComposing {
                    if !keyStrokes.isEmpty {
                        keyStrokes.removeLast()
                    }
                    if romajiConverter.backspace() {
                        updateComposingPreedit(client: sender)
                        return true
                    }
                }

            case .space, .enter:
                if isIdleOrComposing {
                    flushRomajiIntoStateMachine(client: sender)
                }

            case .escape:
                romajiConverter.reset()
                keyStrokes.removeAll()

            case .eisuu:
                flushRomajiIntoStateMachine(client: sender)

            default:
                break
            }
        }

        // 変換要求・確定時に学習対象コンテキストを控える。
        if case .space = keyEvent, case .composing(let reading, _) = stateMachine.phase {
            lastConversionReading = reading
            lastConversionLeftContext = stateMachine.leftContext
            lastFirstCandidate = ""
        }

        let actions = stateMachine.handle(keyEvent, now: now)
        if actions == [.passThrough] {
            return false
        }
        apply(actions, client: sender)
        return true
    }

    public override func commitComposition(_ sender: Any!) {
        let client = sender ?? currentClient
        flushRomajiIntoStateMachine(client: client)
        let actions = stateMachine.handle(.enter, now: ProcessInfo.processInfo.systemUptime)
        apply(actions, client: client)
        super.commitComposition(sender)
    }

    // MARK: - CandidatePanelDelegate

    public func candidatePanel(_ controller: CandidatePanelController, didSelectIndex index: Int) {
        guard currentCandidates.indices.contains(index) else { return }
        let chosen = currentCandidates[index].surface
        let reading = lastConversionReading.isEmpty ? currentCommittedReading : lastConversionReading
        let leftContext = lastConversionLeftContext.isEmpty ? stateMachine.leftContext : lastConversionLeftContext
        let first = lastFirstCandidate.isEmpty ? (currentCandidates.first?.surface ?? "") : lastFirstCandidate
        cancelPrefetch()
        prefetchedCache = nil
        romajiConverter.reset()
        let actions = stateMachine.deactivate()
        apply(actions, client: currentClient)
        if let client = currentClient as? IMKTextInput {
            client.insertText(chosen, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
        }
        recordLearning(reading: reading, leftContext: leftContext, chosen: chosen, first: first)
        clearLearningContext()
    }

    // MARK: - ローマ字合成ヘルパー

    private var isIdleOrComposing: Bool {
        switch stateMachine.phase {
        case .idle, .composing:
            return true
        case .waitingForAI, .converting:
            return false
        }
    }

    private var currentCommittedReading: String {
        if case .composing(let reading, _) = stateMachine.phase {
            return reading
        }
        return ""
    }

    private func flushRomajiIntoStateMachine(client sender: Any?) {
        let flushed = romajiConverter.flush()
        guard !flushed.isEmpty else { return }
        let actions = stateMachine.handle(.character(flushed), now: ProcessInfo.processInfo.systemUptime)
        apply(actions, client: sender)
    }

    private func updateComposingPreedit(client sender: Any?) {
        let combined = currentCommittedReading + romajiConverter.pending
        let textClient = sender as? IMKTextInput
        if combined.isEmpty {
            cancelPrefetch()
            prefetchedCache = nil
            currentCandidates = []
            candidatePanel.hide()
            textClient?.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
            )
            return
        }
        let attrs: [NSAttributedString.Key: Any] = [
            .underlineStyle: NSUnderlineStyle.single.rawValue,
            .underlineColor: NSColor.labelColor,
        ]
        let marked = NSAttributedString(string: combined, attributes: attrs)
        textClient?.setMarkedText(
            marked,
            selectionRange: NSRange(location: combined.count, length: 0),
            replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
        )
        schedulePrefetch()
    }

    // MARK: - キー変換

    private func translateKeyEvent(_ event: NSEvent) -> InputKeyEvent? {
        switch event.keyCode {
        case 36, 76: // Return / Enter
            return .enter
        case 49: // Space
            return .space
        case 51: // Backspace (Delete)
            return .backspace
        case 53: // Escape
            return .escape
        case 126: // Up Arrow
            return .up
        case 125: // Down Arrow
            return .down
        case 102: // JIS 英数
            return .eisuu
        case 104: // JIS かな
            return .kana
        case 48, 115, 116, 117, 119, 121, 123, 124:
            // Tab / Home / PageUp / ForwardDelete / End / PageDown / Left / Right はアプリ側へそのまま渡す。
            return nil
        default:
            guard let chars = event.characters, !chars.isEmpty else {
                return nil
            }
            // 制御文字および macOS ファンクションキー領域 (U+F700...U+F8FF) を弾き、文字化けを防ぐ。
            let isPrintable = chars.unicodeScalars.allSatisfy { scalar in
                scalar.value >= 0x20 && scalar.value != 0x7F && !(0xF700...0xF8FF).contains(scalar.value)
            }
            guard isPrintable else {
                return nil
            }
            return .character(chars)
        }
    }

    // MARK: - 文脈取得

    private func refreshContext(from sender: Any?) {
        guard let client = sender as? IMKTextInput else { return }
        let sel = client.selectedRange()
        guard sel.location != NSNotFound, sel.location > 0 else { return }
        let length = min(sel.location, 256)
        let range = NSRange(location: sel.location - length, length: length)
        if let attributed = client.attributedSubstring(from: range) {
            let left = attributed.string
            let actions = stateMachine.setContext(leftContext: left)
            if !actions.isEmpty {
                apply(actions, client: sender)
            }
        }
    }

    // MARK: - 副作用の適用

    private func apply(_ actions: [InputAction], client sender: Any?) {
        let textClient = sender as? IMKTextInput

        for action in actions {
            switch action {
            case .passThrough:
                break

            case .updatePreedit(let reading, let cursor, let isWaitingForAI):
                let displayReading: String
                let displayCursor: Int
                if isWaitingForAI || reading.isEmpty {
                    displayReading = reading
                    displayCursor = cursor
                } else {
                    displayReading = reading + romajiConverter.pending
                    displayCursor = cursor + romajiConverter.pending.count
                }

                if displayReading.isEmpty {
                    textClient?.setMarkedText(
                        "",
                        selectionRange: NSRange(location: 0, length: 0),
                        replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                    )
                } else {
                    let attrs: [NSAttributedString.Key: Any] = [
                        .underlineStyle: NSUnderlineStyle.single.rawValue,
                        .underlineColor: isWaitingForAI ? NSColor.systemIndigo : NSColor.labelColor,
                    ]
                    let marked = NSAttributedString(string: displayReading, attributes: attrs)
                    textClient?.setMarkedText(
                        marked,
                        selectionRange: NSRange(location: displayCursor, length: 0),
                        replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                    )
                }
                if isWaitingForAI, let rect = caretRect(for: textClient) {
                    scheduleWaitingPanel(near: rect)
                    startTimeoutTimer()
                }

            case .requestAIConversion(let generation, let reading, let leftContext):
                dispatchAIConversion(generation: generation, reading: reading, leftContext: leftContext)

            case .showCandidates(let candidates, let focusedIndex):
                stopTimeoutTimer()
                currentCandidates = candidates
                if lastFirstCandidate.isEmpty, let first = candidates.first {
                    lastFirstCandidate = first.surface
                }
                if let rect = caretRect(for: textClient) {
                    candidatePanel.show(candidates: candidates, focusedIndex: focusedIndex, near: rect)
                }

            case .hideCandidates:
                currentCandidates = []
                candidatePanel.hide()

            case .commit(let text):
                stopTimeoutTimer()
                textClient?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
                recordLearning(
                    reading: lastConversionReading,
                    leftContext: lastConversionLeftContext,
                    chosen: text,
                    first: lastFirstCandidate
                )
                clearLearningContext()

            case .commitWithoutAI(let reading, _):
                stopTimeoutTimer()
                textClient?.insertText(reading, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
                clearLearningContext()

            case .cancelPendingAI:
                stopTimeoutTimer()
                if let bridge = engineBridge {
                    workerQueue.async {
                        bridge.cancel()
                    }
                }

            case .modeChanged:
                break
            }
        }
    }

    private func caretRect(for client: IMKTextInput?) -> NSRect? {
        guard let client else { return nil }
        var rect = NSRect.zero
        client.attributes(forCharacterIndex: 0, lineHeightRectangle: &rect)
        if rect == .zero {
            return NSRect(x: 200, y: 200, width: 1, height: 18)
        }
        return rect
    }

    private func scheduleWaitingPanel(near rect: NSRect) {
        waitingPanelWorkItem?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            if case .waitingForAI = self.stateMachine.phase {
                self.candidatePanel.showWaiting(near: rect)
            }
        }
        waitingPanelWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.waitingPanelDelaySeconds, execute: work)
    }

    private func startTimeoutTimer() {
        timeoutTimer?.invalidate()
        timeoutTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
            guard let self else { return }
            let now = ProcessInfo.processInfo.systemUptime
            let actions = self.stateMachine.tick(now: now)
            if !actions.isEmpty {
                self.apply(actions, client: self.currentClient)
            }
        }
    }

    private func stopTimeoutTimer() {
        timeoutTimer?.invalidate()
        timeoutTimer = nil
        waitingPanelWorkItem?.cancel()
        waitingPanelWorkItem = nil
    }

    private func cancelPrefetch() {
        prefetchWorkItem?.cancel()
        prefetchWorkItem = nil
        prefetchGeneration &+= 1
    }

    private func schedulePrefetch() {
        cancelPrefetch()
        guard let bridge = engineBridge,
              stateMachine.mode != .direct,
              romajiConverter.pending.isEmpty,
              case .composing(let reading, _) = stateMachine.phase,
              !reading.isEmpty else {
            return
        }
        let leftContext = stateMachine.leftContext
        if let cached = prefetchedCache,
           cached.reading == reading,
           cached.leftContext == leftContext,
           !cached.candidates.isEmpty {
            return
        }

        let gen = prefetchGeneration
        let settings = settingsModel.settings
        let capturedKeys = keyStrokes
        let work = DispatchWorkItem { [weak self] in
            guard let self,
                  self.prefetchGeneration == gen,
                  case .composing(let curReading, _) = self.stateMachine.phase,
                  curReading == reading,
                  self.stateMachine.leftContext == leftContext else {
                return
            }
            self.workerQueue.async { [weak self] in
                guard bridge.status == AsteriaEngineABI.statusReady else { return }
                bridge.setThinkPreset(Int32(settings.thinkPreset))
                do {
                    let start = ProcessInfo.processInfo.systemUptime
                    let raw = try bridge.choose(
                        reading: reading,
                        keys: capturedKeys,
                        leftContext: leftContext.isEmpty ? nil : leftContext,
                        followingContext: nil,
                        timeoutMs: AsteriaConstants.defaultTimeoutMs
                    )
                    let baseCandidates = raw.map { entry in
                        Candidate(
                            surface: entry.surface,
                            reading: entry.reading,
                            source: CandidateSource(rawValue: entry.source) ?? .lattice
                        )
                    }
                    let candidates = Self.enrichCandidates(
                        reading: reading,
                        leftContext: leftContext,
                        keys: capturedKeys,
                        primary: baseCandidates,
                        bridge: bridge,
                        deadline: start + AsteriaConstants.defaultTimeoutSeconds
                    )
                    let elapsedMs = Int((ProcessInfo.processInfo.systemUptime - start) * 1000)
                    DispatchQueue.main.async {
                        guard let self, self.prefetchGeneration == gen else { return }
                        if !candidates.isEmpty {
                            self.prefetchedCache = (reading: reading, leftContext: leftContext, candidates: candidates)
                            EngineBridge.log("prefetch: OK candidates=\(candidates.count) keys=\(capturedKeys.count) elapsed_ms=\(elapsedMs)")
                            // スペース押下前に予測候補を表示する (1 番目は Space と同じ答え、ADR 0122)。
                            if settings.showSuggestions,
                               self.romajiConverter.pending.isEmpty,
                               case .composing(let curReading, _) = self.stateMachine.phase,
                               curReading == reading,
                               self.stateMachine.leftContext == leftContext,
                               let rect = self.caretRect(for: self.currentClient as? IMKTextInput) {
                                self.currentCandidates = candidates
                                self.candidatePanel.show(candidates: candidates, focusedIndex: 0, near: rect)
                            }
                        }
                    }
                } catch {
                    // 先回り変換の失敗は無視し、Space 押下時に通常変換へ進む。
                }
            }
        }
        prefetchWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.prefetchDelaySeconds, execute: work)
    }

    private func clearLearningContext() {
        lastConversionReading = ""
        lastConversionLeftContext = ""
        lastFirstCandidate = ""
        keyStrokes.removeAll()
    }

    private func recordLearning(reading: String, leftContext: String, chosen: String, first: String) {
        guard settingsModel.settings.userLearningEnabled,
              !reading.isEmpty,
              !chosen.isEmpty,
              let bridge = engineBridge else {
            return
        }
        let effectiveFirst = first.isEmpty ? chosen : first
        let segments = [LearnSegment(reading: reading, chosen: chosen, first: effectiveFirst)]
        workerQueue.async {
            bridge.learn(
                reading: reading,
                leftContext: leftContext.isEmpty ? nil : leftContext,
                segments: segments
            )
        }
    }

    private func dispatchAIConversion(generation: UInt64, reading: String, leftContext: String) {
        cancelPrefetch()
        if let cached = prefetchedCache,
           cached.reading == reading,
           cached.leftContext == leftContext,
           !cached.candidates.isEmpty {
            prefetchedCache = nil
            EngineBridge.log("choose: HIT cache candidates=\(cached.candidates.count) elapsed_ms=0 (gen=\(generation))")
            let actions = stateMachine.receiveAIResult(
                generation: generation,
                reading: reading,
                leftContext: leftContext,
                candidates: cached.candidates
            )
            apply(actions, client: currentClient)
            return
        }
        prefetchedCache = nil

        let bridge = engineBridge
        let settings = settingsModel.settings
        let capturedKeys = keyStrokes
        workerQueue.async { [weak self] in
            let start = ProcessInfo.processInfo.systemUptime
            let deadline = start + AsteriaConstants.defaultTimeoutSeconds
            var resultCandidates: [Candidate] = []
            if let bridge {
                if !bridge.warmUp(settings: settings) {
                    EngineBridge.log("choose: warmUp returned false (gen=\(generation))")
                }
                bridge.setThinkPreset(Int32(settings.thinkPreset))

                // モデル読み込み中 (LOADING / NOT_READY) は期限まで待機して再試行する。
                while ProcessInfo.processInfo.systemUptime < deadline {
                    let st = bridge.status
                    if st == AsteriaEngineABI.statusReady {
                        break
                    }
                    if st == AsteriaEngineABI.statusFailed {
                        EngineBridge.log("choose: engine status=FAILED (gen=\(generation))")
                        break
                    }
                    Thread.sleep(forTimeInterval: 0.05)
                }

                while true {
                    let remainingMs = UInt32(max(100, Int((deadline - ProcessInfo.processInfo.systemUptime) * 1000)))
                    do {
                        let raw = try bridge.choose(
                            reading: reading,
                            keys: capturedKeys,
                            leftContext: leftContext.isEmpty ? nil : leftContext,
                            followingContext: nil,
                            timeoutMs: remainingMs
                        )
                        let baseCandidates = raw.map { entry in
                            Candidate(
                                surface: entry.surface,
                                reading: entry.reading,
                                source: CandidateSource(rawValue: entry.source) ?? .lattice
                            )
                        }
                        resultCandidates = Self.enrichCandidates(
                            reading: reading,
                            leftContext: leftContext,
                            keys: capturedKeys,
                            primary: baseCandidates,
                            bridge: bridge,
                            deadline: deadline
                        )
                        let elapsedMs = Int((ProcessInfo.processInfo.systemUptime - start) * 1000)
                        EngineBridge.log("choose: OK candidates=\(resultCandidates.count) elapsed_ms=\(elapsedMs) (gen=\(generation))")
                        break
                    } catch EngineBridgeError.status(let code) where code == AsteriaEngineABI.notReady && ProcessInfo.processInfo.systemUptime < deadline {
                        Thread.sleep(forTimeInterval: 0.05)
                        continue
                    } catch {
                        let elapsedMs = Int((ProcessInfo.processInfo.systemUptime - start) * 1000)
                        EngineBridge.log("choose: FAILED err=\(error) status=\(bridge.status) elapsed_ms=\(elapsedMs) (gen=\(generation))")
                        resultCandidates = []
                        break
                    }
                }
            } else {
                EngineBridge.log("choose: engineBridge is nil (gen=\(generation))")
            }
            DispatchQueue.main.async {
                guard let self else { return }
                let actions = self.stateMachine.receiveAIResult(
                    generation: generation,
                    reading: reading,
                    leftContext: leftContext,
                    candidates: resultCandidates
                )
                self.apply(actions, client: self.currentClient)
            }
        }
    }

    /// 記号・書き間違い補正辞書を適用し、エンジン側が未補正かつ読みのまま返ってきたときだけ
    /// `TypoKeyLattice` の上位仮説(最大 2 件)を時間上限内で補完する。
    private static func enrichCandidates(
        reading: String,
        leftContext: String,
        keys: [EngineKeyStroke],
        primary: [Candidate],
        bridge: EngineBridge,
        deadline: TimeInterval
    ) -> [Candidate] {
        var candidates = SpellingHints.apply(for: reading, to: primary)
        candidates = SymbolSuggestions.append(for: reading, to: candidates)

        let hasEngineCorrection = candidates.contains { $0.source == .corrected }
        let topIsRawReading = candidates.first.map { $0.surface == reading } ?? true
        guard !hasEngineCorrection, topIsRawReading, !keys.isEmpty else {
            return candidates
        }

        let rawKeys = keys.map(\.key).joined()
        let hypotheses = TypoKeyLattice.generate(rawKeys: rawKeys, originalReading: reading, limit: 2)
        guard !hypotheses.isEmpty else {
            return candidates
        }

        var seen = Set(candidates.map(\.surface))
        var extraCorrections: [Candidate] = []
        for hyp in hypotheses {
            let remaining = deadline - ProcessInfo.processInfo.systemUptime
            guard remaining > 0.35 else { break }
            let timeoutMs = UInt32(min(500, Int(remaining * 1000)))
            if let altRaw = try? bridge.choose(
                reading: hyp.reading,
                keys: [],
                leftContext: leftContext.isEmpty ? nil : leftContext,
                followingContext: nil,
                timeoutMs: timeoutMs
            ), let best = altRaw.first, best.surface != reading, best.surface != hyp.reading {
                if seen.insert(best.surface).inserted {
                    extraCorrections.append(
                        Candidate(surface: best.surface, reading: hyp.reading, source: .corrected, annotation: "補正")
                    )
                }
            }
        }
        if !extraCorrections.isEmpty {
            EngineBridge.log("typo-lattice: added=\(extraCorrections.count)")
            return extraCorrections + candidates
        }
        return candidates
    }
}
#endif
