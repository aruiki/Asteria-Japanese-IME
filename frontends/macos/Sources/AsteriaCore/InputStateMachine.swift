// ADR 0067 に基づく純粋な入力状態機械。
// - 正常な AI 準備・推論中は読みの表示と編集を継続する。
// - 候補一覧と Space 変換は AI の初回結果を待つ (生の辞書候補を先出ししない)。
// - 欄変更・取消・リセットで世代カウンタを進め、古い結果を確実に失効させる。
// - 待機中の Space / ↑ / ↓ は待ち開始から 0.4 秒まで列に並べる。
// - 3.0 秒待っても AI の結果が出なければ `commitWithoutAI` で確定し、打鍵を失わない。

import Foundation

/// キー入力後にフロントエンドへ指示する副作用。
public enum InputAction: Equatable, Sendable {
    case passThrough
    case updatePreedit(reading: String, cursor: Int, isWaitingForAI: Bool)
    case requestAIConversion(generation: UInt64, reading: String, leftContext: String)
    case showCandidates(candidates: [Candidate], focusedIndex: Int)
    case hideCandidates
    case commit(text: String)
    case commitWithoutAI(reading: String, reason: FallbackReason)
    case cancelPendingAI(generation: UInt64)
    case modeChanged(InputMode)
}

public enum FallbackReason: Equatable, Sendable {
    case timeout3s
    case aiUnavailable
}

/// 変換待ち中にキューへ積むキー。
public enum QueuedNavKey: Equatable, Sendable {
    case space
    case up
    case down
}

/// 状態機械の状態。
public enum CompositionPhase: Equatable, Sendable {
    /// 入力なし。
    case idle
    /// 読みを入力・編集中 (AI 初回結果を待たずに表示できる)。
    case composing(reading: String, cursor: Int)
    /// Space 押下後、AI の初回結果を待機中 (ADR 0067)。
    case waitingForAI(generation: UInt64, reading: String, leftContext: String, startedAt: TimeInterval)
    /// AI の結果が到着し、候補を表示中。
    case converting(generation: UInt64, reading: String, candidates: [Candidate], focusedIndex: Int)
}

public enum InputKeyEvent: Equatable, Sendable {
    case character(String)
    case backspace
    case space
    case up
    case down
    case enter
    case escape
    case eisuu
    case kana
}

public struct InputStateMachine: Sendable {
    /// 待機開始から繰り返し Space / ↑ / ↓ をキューする上限秒数 (ADR 0067)。
    public static let navQueueWindowSeconds: TimeInterval = 0.4
    /// AI 結果を待つ最大秒数。超過時は AI なしで確定する (ADR 0067)。
    public static let aiTimeoutSeconds: TimeInterval = AsteriaConstants.defaultTimeoutSeconds

    public private(set) var phase: CompositionPhase = .idle
    public private(set) var mode: InputMode = .hiragana
    public private(set) var generation: UInt64 = 0
    public private(set) var leftContext: String = ""
    public private(set) var queuedNavKeys: [QueuedNavKey] = []
    public private(set) var pendingCommitOnAIResult: Bool = false
    public private(set) var pendingFollowUpText: String = ""

    public init(initialMode: InputMode = .hiragana) {
        self.mode = initialMode
    }

    /// 欄の文脈 (左文脈) を更新する。文脈が変わった場合は待機中要求を失効させる。
    public mutating func setContext(leftContext newContext: String) -> [InputAction] {
        guard newContext != leftContext else { return [] }
        leftContext = newContext
        if case .waitingForAI = phase {
            return invalidateAndReset()
        }
        return []
    }

    /// 入力モードを切り替える (英数 / かな など)。
    public mutating func setMode(_ newMode: InputMode) -> [InputAction] {
        guard newMode != mode else { return [] }
        mode = newMode
        var actions: [InputAction] = [.modeChanged(newMode)]
        if newMode == .direct {
            actions.append(contentsOf: commitCurrentImmediately())
        }
        return actions
    }

    /// キーイベントを処理する。`now` は単調増加時刻 (秒)。
    public mutating func handle(_ event: InputKeyEvent, now: TimeInterval) -> [InputAction] {
        switch event {
        case .eisuu:
            return setMode(.direct)
        case .kana:
            return setMode(.hiragana)
        default:
            break
        }

        // 直接入力モード中は素通り。
        if mode == .direct {
            return [.passThrough]
        }

        switch phase {
        case .idle:
            return handleIdle(event)
        case .composing(let reading, let cursor):
            return handleComposing(event, reading: reading, cursor: cursor, now: now)
        case .waitingForAI(let gen, let reading, let ctx, let startedAt):
            return handleWaiting(event, generation: gen, reading: reading, leftContext: ctx, startedAt: startedAt, now: now)
        case .converting(let gen, let reading, let candidates, let focused):
            return handleConverting(event, generation: gen, reading: reading, candidates: candidates, focusedIndex: focused)
        }
    }

    /// 定期チェックで 3 秒タイムアウトを確認する。
    public mutating func tick(now: TimeInterval) -> [InputAction] {
        guard case .waitingForAI(let gen, let reading, _, let startedAt) = phase else {
            return []
        }
        guard now - startedAt >= Self.aiTimeoutSeconds else {
            return []
        }
        return fallbackCommitWithoutAI(generation: gen, reading: reading, reason: .timeout3s)
    }

    /// AI からの初回結果を受け取る。
    /// 世代・読み・文脈が一致しない古い結果は破棄する (ADR 0067)。
    public mutating func receiveAIResult(
        generation resultGen: UInt64,
        reading resultReading: String,
        leftContext resultContext: String,
        candidates: [Candidate]
    ) -> [InputAction] {
        guard case .waitingForAI(let currentGen, let currentReading, let currentContext, _) = phase else {
            return []
        }
        guard resultGen == currentGen,
              resultReading == currentReading,
              resultContext == currentContext else {
            return []
        }

        if candidates.isEmpty {
            return fallbackCommitWithoutAI(generation: currentGen, reading: currentReading, reason: .aiUnavailable)
        }

        // 待機中に押された Space / ↑ / ↓ を順番に適用する。
        var focusedIndex = 0
        for key in queuedNavKeys {
            switch key {
            case .space, .down:
                focusedIndex = (focusedIndex + 1) % candidates.count
            case .up:
                focusedIndex = (focusedIndex - 1 + candidates.count) % candidates.count
            }
        }
        let shouldCommit = pendingCommitOnAIResult
        let followUp = pendingFollowUpText
        queuedNavKeys.removeAll()
        pendingCommitOnAIResult = false
        pendingFollowUpText = ""

        if shouldCommit {
            let committed = candidates[focusedIndex].surface + followUp
            phase = .idle
            return [.hideCandidates, .commit(text: committed)]
        }

        if !followUp.isEmpty {
            // 待機中に続けて文字が打たれていた場合は、待っていた変換を確定してから続ける。
            let committed = candidates[focusedIndex].surface
            phase = .composing(reading: followUp, cursor: followUp.count)
            return [
                .hideCandidates,
                .commit(text: committed),
                .updatePreedit(reading: followUp, cursor: followUp.count, isWaitingForAI: false),
            ]
        }

        phase = .converting(
            generation: currentGen,
            reading: currentReading,
            candidates: candidates,
            focusedIndex: focusedIndex
        )
        return [
            .updatePreedit(reading: candidates[focusedIndex].surface, cursor: candidates[focusedIndex].surface.count, isWaitingForAI: false),
            .showCandidates(candidates: candidates, focusedIndex: focusedIndex),
        ]
    }

    /// 欄切替・フォーカス喪失などで待機中要求と候補をすべて失効させる。
    public mutating func deactivate() -> [InputAction] {
        return invalidateAndReset()
    }

    /// AI が利用不能な場合のフォールバック。
    public mutating func reportAIUnavailable(generation failedGen: UInt64) -> [InputAction] {
        guard case .waitingForAI(let currentGen, let reading, _, _) = phase,
              failedGen == currentGen else {
            return []
        }
        return fallbackCommitWithoutAI(generation: currentGen, reading: reading, reason: .aiUnavailable)
    }

    // MARK: - 内部遷移

    private mutating func handleIdle(_ event: InputKeyEvent) -> [InputAction] {
        switch event {
        case .character(let ch) where !ch.isEmpty:
            let reading = ch
            phase = .composing(reading: reading, cursor: reading.count)
            return [.updatePreedit(reading: reading, cursor: reading.count, isWaitingForAI: false)]
        default:
            return [.passThrough]
        }
    }

    private mutating func handleComposing(_ event: InputKeyEvent, reading: String, cursor: Int, now: TimeInterval) -> [InputAction] {
        switch event {
        case .character(let ch):
            let updated = reading + ch
            phase = .composing(reading: updated, cursor: updated.count)
            return [.updatePreedit(reading: updated, cursor: updated.count, isWaitingForAI: false)]

        case .backspace:
            guard !reading.isEmpty else {
                phase = .idle
                return [.hideCandidates, .updatePreedit(reading: "", cursor: 0, isWaitingForAI: false)]
            }
            var updated = reading
            updated.removeLast()
            if updated.isEmpty {
                phase = .idle
                return [.hideCandidates, .updatePreedit(reading: "", cursor: 0, isWaitingForAI: false)]
            }
            phase = .composing(reading: updated, cursor: updated.count)
            return [.updatePreedit(reading: updated, cursor: updated.count, isWaitingForAI: false)]

        case .space:
            generation &+= 1
            queuedNavKeys.removeAll()
            pendingCommitOnAIResult = false
            pendingFollowUpText = ""
            phase = .waitingForAI(
                generation: generation,
                reading: reading,
                leftContext: leftContext,
                startedAt: now
            )
            // ADR 0067: 生の辞書候補は出さず、AI の初回結果を待つ。
            return [
                .hideCandidates,
                .updatePreedit(reading: reading, cursor: reading.count, isWaitingForAI: true),
                .requestAIConversion(generation: generation, reading: reading, leftContext: leftContext),
            ]

        case .enter:
            phase = .idle
            return [.hideCandidates, .commit(text: reading)]

        case .escape:
            phase = .idle
            return [.hideCandidates, .updatePreedit(reading: "", cursor: 0, isWaitingForAI: false)]

        case .up, .down, .eisuu, .kana:
            return []
        }
    }

    private mutating func handleWaiting(
        _ event: InputKeyEvent,
        generation currentGen: UInt64,
        reading: String,
        leftContext: String,
        startedAt: TimeInterval,
        now: TimeInterval
    ) -> [InputAction] {
        // 3 秒超過チェック。
        if now - startedAt >= Self.aiTimeoutSeconds {
            return fallbackCommitWithoutAI(generation: currentGen, reading: reading, reason: .timeout3s)
        }

        switch event {
        case .space:
            if now - startedAt <= Self.navQueueWindowSeconds {
                queuedNavKeys.append(.space)
            }
            return []

        case .up:
            if now - startedAt <= Self.navQueueWindowSeconds {
                queuedNavKeys.append(.up)
            }
            return []

        case .down:
            if now - startedAt <= Self.navQueueWindowSeconds {
                queuedNavKeys.append(.down)
            }
            return []

        case .enter:
            // Space 後の Enter は結果到着後に確定する (ADR 0067)。
            pendingCommitOnAIResult = true
            return []

        case .character(let ch):
            // 続けて打った文字は、待っている変換を確定してから入る。
            pendingFollowUpText += ch
            return []

        case .escape, .backspace:
            // 変換だけをやめ、読みを残す (ADR 0067)。
            generation &+= 1
            queuedNavKeys.removeAll()
            pendingCommitOnAIResult = false
            pendingFollowUpText = ""
            phase = .composing(reading: reading, cursor: reading.count)
            return [
                .cancelPendingAI(generation: currentGen),
                .hideCandidates,
                .updatePreedit(reading: reading, cursor: reading.count, isWaitingForAI: false),
            ]

        case .eisuu, .kana:
            return []
        }
    }

    private mutating func handleConverting(
        _ event: InputKeyEvent,
        generation currentGen: UInt64,
        reading: String,
        candidates: [Candidate],
        focusedIndex: Int
    ) -> [InputAction] {
        guard !candidates.isEmpty else {
            phase = .composing(reading: reading, cursor: reading.count)
            return [.hideCandidates, .updatePreedit(reading: reading, cursor: reading.count, isWaitingForAI: false)]
        }

        switch event {
        case .space, .down:
            let next = (focusedIndex + 1) % candidates.count
            phase = .converting(generation: currentGen, reading: reading, candidates: candidates, focusedIndex: next)
            let text = candidates[next].surface
            return [
                .updatePreedit(reading: text, cursor: text.count, isWaitingForAI: false),
                .showCandidates(candidates: candidates, focusedIndex: next),
            ]

        case .up:
            let prev = (focusedIndex - 1 + candidates.count) % candidates.count
            phase = .converting(generation: currentGen, reading: reading, candidates: candidates, focusedIndex: prev)
            let text = candidates[prev].surface
            return [
                .updatePreedit(reading: text, cursor: text.count, isWaitingForAI: false),
                .showCandidates(candidates: candidates, focusedIndex: prev),
            ]

        case .enter:
            let chosen = candidates[focusedIndex].surface
            phase = .idle
            return [.hideCandidates, .commit(text: chosen)]

        case .escape, .backspace:
            phase = .composing(reading: reading, cursor: reading.count)
            return [
                .hideCandidates,
                .updatePreedit(reading: reading, cursor: reading.count, isWaitingForAI: false),
            ]

        case .character(let ch):
            let chosen = candidates[focusedIndex].surface
            phase = .composing(reading: ch, cursor: ch.count)
            return [
                .hideCandidates,
                .commit(text: chosen),
                .updatePreedit(reading: ch, cursor: ch.count, isWaitingForAI: false),
            ]

        case .eisuu, .kana:
            return []
        }
    }

    private mutating func fallbackCommitWithoutAI(
        generation currentGen: UInt64,
        reading: String,
        reason: FallbackReason
    ) -> [InputAction] {
        let followUp = pendingFollowUpText
        queuedNavKeys.removeAll()
        pendingCommitOnAIResult = false
        pendingFollowUpText = ""
        generation &+= 1
        phase = .idle

        var actions: [InputAction] = [
            .cancelPendingAI(generation: currentGen),
            .hideCandidates,
            .commitWithoutAI(reading: reading, reason: reason),
        ]
        if !followUp.isEmpty {
            phase = .composing(reading: followUp, cursor: followUp.count)
            actions.append(.updatePreedit(reading: followUp, cursor: followUp.count, isWaitingForAI: false))
        }
        return actions
    }

    private mutating func commitCurrentImmediately() -> [InputAction] {
        switch phase {
        case .idle:
            return []
        case .composing(let reading, _):
            phase = .idle
            return [.hideCandidates, .commit(text: reading)]
        case .waitingForAI(let gen, let reading, _, _):
            return fallbackCommitWithoutAI(generation: gen, reading: reading, reason: .aiUnavailable)
        case .converting(_, _, let candidates, let idx):
            let text = candidates.indices.contains(idx) ? candidates[idx].surface : ""
            phase = .idle
            return text.isEmpty ? [.hideCandidates] : [.hideCandidates, .commit(text: text)]
        }
    }

    private mutating func invalidateAndReset() -> [InputAction] {
        let prev = phase
        generation &+= 1
        queuedNavKeys.removeAll()
        pendingCommitOnAIResult = false
        pendingFollowUpText = ""
        phase = .idle

        var actions: [InputAction] = [.hideCandidates]
        if case .waitingForAI(let gen, _, _, _) = prev {
            actions.append(.cancelPendingAI(generation: gen))
        }
        if prev != .idle {
            actions.append(.updatePreedit(reading: "", cursor: 0, isWaitingForAI: false))
        }
        return actions
    }
}
