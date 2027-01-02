// ネイティブ AppKit 浮動候補パネル (`NSPanel` + `NSTableView`)。
// Dark Mode・Reduce Motion・ページ送り・「思考中...」待機状態に対応する。
#if os(macOS)
import AppKit
import AsteriaCore

public protocol CandidatePanelDelegate: AnyObject {
    func candidatePanel(_ controller: CandidatePanelController, didSelectIndex index: Int)
}

public final class CandidatePanelController: NSObject, NSTableViewDataSource, NSTableViewDelegate {
    public weak var delegate: CandidatePanelDelegate?

    private let panel: NSPanel
    private let scrollView: NSScrollView
    private let tableView: NSTableView
    private let statusLabel: NSTextField
    private let pageLabel: NSTextField

    private var candidates: [Candidate] = []
    private var focusedIndex: Int = 0
    private var pageSize: Int = 9

    public override init() {
        let style: NSWindow.StyleMask = [.nonactivatingPanel, .borderless]
        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 300, height: 220),
            styleMask: style,
            backing: .buffered,
            defer: false
        )
        panel.level = .popUpMenu
        panel.isFloatingPanel = true
        panel.hidesOnDeactivate = false
        panel.hasShadow = true
        panel.backgroundColor = .clear
        panel.isOpaque = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]

        let visualEffect = NSVisualEffectView(frame: panel.contentView?.bounds ?? .zero)
        visualEffect.autoresizingMask = [.width, .height]
        visualEffect.material = .popover
        visualEffect.blendingMode = .behindWindow
        visualEffect.state = .active
        visualEffect.wantsLayer = true
        visualEffect.layer?.cornerRadius = 10
        visualEffect.layer?.masksToBounds = true
        visualEffect.layer?.borderWidth = 0.5
        visualEffect.layer?.borderColor = NSColor.separatorColor.cgColor

        statusLabel = NSTextField(labelWithString: "思考中...")
        statusLabel.font = .systemFont(ofSize: 13)
        statusLabel.textColor = .secondaryLabelColor
        statusLabel.alignment = .left
        statusLabel.isHidden = true
        statusLabel.translatesAutoresizingMaskIntoConstraints = false

        pageLabel = NSTextField(labelWithString: "")
        pageLabel.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        pageLabel.textColor = .tertiaryLabelColor
        pageLabel.alignment = .right
        pageLabel.translatesAutoresizingMaskIntoConstraints = false

        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("candidate"))
        column.resizingMask = .autoresizingMask

        tableView = NSTableView(frame: .zero)
        tableView.addTableColumn(column)
        tableView.headerView = nil
        tableView.rowHeight = 28
        tableView.intercellSpacing = NSSize(width: 0, height: 2)
        tableView.backgroundColor = .clear
        tableView.selectionHighlightStyle = .regular
        tableView.allowsEmptySelection = false

        scrollView = NSScrollView(frame: .zero)
        scrollView.documentView = tableView
        scrollView.hasVerticalScroller = false
        scrollView.drawsBackground = false
        scrollView.translatesAutoresizingMaskIntoConstraints = false

        super.init()

        tableView.dataSource = self
        tableView.delegate = self
        tableView.action = #selector(tableClicked(_:))
        tableView.target = self

        visualEffect.addSubview(scrollView)
        visualEffect.addSubview(statusLabel)
        visualEffect.addSubview(pageLabel)
        panel.contentView = visualEffect

        NSLayoutConstraint.activate([
            scrollView.topAnchor.constraint(equalTo: visualEffect.topAnchor, constant: 6),
            scrollView.leadingAnchor.constraint(equalTo: visualEffect.leadingAnchor, constant: 6),
            scrollView.trailingAnchor.constraint(equalTo: visualEffect.trailingAnchor, constant: -6),
            scrollView.bottomAnchor.constraint(equalTo: pageLabel.topAnchor, constant: -2),

            statusLabel.centerYAnchor.constraint(equalTo: visualEffect.centerYAnchor),
            statusLabel.leadingAnchor.constraint(equalTo: visualEffect.leadingAnchor, constant: 14),
            statusLabel.trailingAnchor.constraint(equalTo: visualEffect.trailingAnchor, constant: -14),

            pageLabel.leadingAnchor.constraint(equalTo: visualEffect.leadingAnchor, constant: 10),
            pageLabel.trailingAnchor.constraint(equalTo: visualEffect.trailingAnchor, constant: -10),
            pageLabel.bottomAnchor.constraint(equalTo: visualEffect.bottomAnchor, constant: -6),
            pageLabel.heightAnchor.constraint(equalToConstant: 14),
        ])
    }

    public func setPageSize(_ size: Int) {
        pageSize = max(5, min(15, size))
    }

    /// ADR 0067: AI 初回結果の到着前に「思考中...」のみを表示する (生辞書候補は出さない)。
    public func showWaiting(near caretRect: NSRect) {
        candidates = []
        focusedIndex = 0
        scrollView.isHidden = true
        statusLabel.stringValue = "思考中..."
        statusLabel.isHidden = false
        pageLabel.stringValue = ""
        tableView.reloadData()
        positionPanel(near: caretRect, contentSize: NSSize(width: 160, height: 42))
        showPanelWindow()
    }

    /// 候補一覧を表示・更新する。
    public func show(candidates newCandidates: [Candidate], focusedIndex newFocused: Int, near caretRect: NSRect) {
        guard !newCandidates.isEmpty else {
            hide()
            return
        }
        candidates = newCandidates
        focusedIndex = max(0, min(newCandidates.count - 1, newFocused))
        statusLabel.isHidden = true
        scrollView.isHidden = false

        let pageRange = currentPageRange()
        let visibleCount = pageRange.count
        let height = CGFloat(visibleCount) * (tableView.rowHeight + tableView.intercellSpacing.height) + 28
        let width = calculatePanelWidth(for: pageRange, near: caretRect)
        if let column = tableView.tableColumns.first {
            column.width = max(120, width - 12)
        }

        let currentPage = (focusedIndex / pageSize) + 1
        let totalPages = max(1, (candidates.count + pageSize - 1) / pageSize)
        pageLabel.stringValue = totalPages > 1 ? "\(currentPage) / \(totalPages)" : ""

        tableView.reloadData()
        let rowInPage = focusedIndex - pageRange.lowerBound
        if rowInPage >= 0 && rowInPage < visibleCount {
            tableView.selectRowIndexes(IndexSet(integer: rowInPage), byExtendingSelection: false)
            tableView.scrollRowToVisible(rowInPage)
        }

        positionPanel(near: caretRect, contentSize: NSSize(width: width, height: height))
        showPanelWindow()
    }

    public func hide() {
        panel.orderOut(nil)
    }

    private func calculatePanelWidth(for pageRange: Range<Int>, near caretRect: NSRect) -> CGFloat {
        let minWidth: CGFloat = 260
        let screenVisibleWidth = (NSScreen.screens.first(where: { $0.frame.contains(caretRect.origin) }) ?? NSScreen.main)?.visibleFrame.width ?? 1024
        let maxWidth = max(minWidth, min(720, screenVisibleWidth - 24))

        let textAttrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 14)]
        let noteAttrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 11)]

        // スクロールビュー余白 + 行番号 + 左右パディング
        let chromeWidth: CGFloat = 6 + 6 + 14 + 4 + 12 + 12
        var bestWidth = minWidth

        for index in pageRange {
            let candidate = candidates[index]
            let textWidth = ceil((candidate.surface as NSString).size(withAttributes: textAttrs).width)
            let noteWidth: CGFloat
            if candidate.annotation.isEmpty {
                noteWidth = 0
            } else {
                noteWidth = ceil((candidate.annotation as NSString).size(withAttributes: noteAttrs).width) + 12
            }
            bestWidth = max(bestWidth, textWidth + noteWidth + chromeWidth)
        }

        return min(maxWidth, bestWidth)
    }

    private func showPanelWindow() {
        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        if !panel.isVisible {
            if reduceMotion {
                panel.alphaValue = 1.0
                panel.orderFrontRegardless()
            } else {
                panel.alphaValue = 0.0
                panel.orderFrontRegardless()
                NSAnimationContext.runAnimationGroup { ctx in
                    ctx.duration = 0.10
                    panel.animator().alphaValue = 1.0
                }
            }
        }
    }

    private func currentPageRange() -> Range<Int> {
        guard !candidates.isEmpty else { return 0..<0 }
        let start = (focusedIndex / pageSize) * pageSize
        let end = min(start + pageSize, candidates.count)
        return start..<end
    }

    private func positionPanel(near caretRect: NSRect, contentSize: NSSize) {
        var origin = NSPoint(x: caretRect.minX, y: caretRect.minY - contentSize.height - 6)
        if let screen = NSScreen.screens.first(where: { $0.frame.contains(caretRect.origin) }) ?? NSScreen.main {
            let visible = screen.visibleFrame
            if origin.x + contentSize.width > visible.maxX - 8 {
                origin.x = visible.maxX - contentSize.width - 8
            }
            if origin.x < visible.minX + 8 {
                origin.x = visible.minX + 8
            }
            if origin.y < visible.minY {
                // 下に収まらない場合はキャレットの上側に出す。
                origin.y = caretRect.maxY + 6
            }
        }
        panel.setFrame(NSRect(origin: origin, size: contentSize), display: true)
    }

    @objc private func tableClicked(_ sender: Any?) {
        let row = tableView.clickedRow
        let range = currentPageRange()
        let absoluteIndex = range.lowerBound + row
        guard row >= 0, candidates.indices.contains(absoluteIndex) else { return }
        delegate?.candidatePanel(self, didSelectIndex: absoluteIndex)
    }

    // MARK: - NSTableViewDataSource

    public func numberOfRows(in tableView: NSTableView) -> Int {
        currentPageRange().count
    }

    // MARK: - NSTableViewDelegate

    public func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let range = currentPageRange()
        let absoluteIndex = range.lowerBound + row
        guard candidates.indices.contains(absoluteIndex) else { return nil }
        let candidate = candidates[absoluteIndex]

        let id = NSUserInterfaceItemIdentifier("AsteriaCandidateCell")
        let cell = (tableView.makeView(withIdentifier: id, owner: nil) as? NSTableCellView) ?? {
            let v = NSTableCellView()
            v.identifier = id

            let indexLabel = NSTextField(labelWithString: "")
            indexLabel.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
            indexLabel.textColor = .tertiaryLabelColor
            indexLabel.tag = 1
            indexLabel.translatesAutoresizingMaskIntoConstraints = false
            indexLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

            let textLabel = NSTextField(labelWithString: "")
            textLabel.font = .systemFont(ofSize: 14)
            textLabel.textColor = .labelColor
            textLabel.lineBreakMode = .byTruncatingTail
            textLabel.tag = 2
            textLabel.translatesAutoresizingMaskIntoConstraints = false
            textLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

            let noteLabel = NSTextField(labelWithString: "")
            noteLabel.font = .systemFont(ofSize: 11)
            noteLabel.textColor = .secondaryLabelColor
            noteLabel.lineBreakMode = .byTruncatingTail
            noteLabel.tag = 3
            noteLabel.translatesAutoresizingMaskIntoConstraints = false
            noteLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

            v.addSubview(indexLabel)
            v.addSubview(textLabel)
            v.addSubview(noteLabel)
            NSLayoutConstraint.activate([
                indexLabel.leadingAnchor.constraint(equalTo: v.leadingAnchor, constant: 6),
                indexLabel.centerYAnchor.constraint(equalTo: v.centerYAnchor),
                indexLabel.widthAnchor.constraint(equalToConstant: 14),

                textLabel.leadingAnchor.constraint(equalTo: indexLabel.trailingAnchor, constant: 4),
                textLabel.centerYAnchor.constraint(equalTo: v.centerYAnchor),

                noteLabel.leadingAnchor.constraint(greaterThanOrEqualTo: textLabel.trailingAnchor, constant: 8),
                noteLabel.trailingAnchor.constraint(equalTo: v.trailingAnchor, constant: -8),
                noteLabel.centerYAnchor.constraint(equalTo: v.centerYAnchor),
            ])
            return v
        }()

        (cell.viewWithTag(1) as? NSTextField)?.stringValue = "\(row + 1)"
        (cell.viewWithTag(2) as? NSTextField)?.stringValue = candidate.surface
        (cell.viewWithTag(3) as? NSTextField)?.stringValue = candidate.annotation
        cell.toolTip = candidate.surface
        return cell
    }
}
#endif
