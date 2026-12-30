import AppKit
import GearoKit
import SwiftUI

struct Composer: View {
    @Environment(Store.self) private var store
    @Environment(\.textScale) private var scale
    @State private var height: CGFloat = 0
    @State private var focused = false

    var body: some View {
        @Bindable var store = store
        let empty = store.draft.allSatisfy(\.isWhitespace)
        let limit = 200 * scale
        VStack(alignment: .leading, spacing: 8) {
            if store.editing != nil {
                HStack {
                    Label(store.t("Đang sửa tin đã gửi. Gửi lại thì các tin phía sau sẽ mất, thay bằng câu trả lời mới.",
                        "Editing a sent message. Resending replaces everything after it with a new answer."), systemImage: "pencil")
                    Spacer()
                    Button(store.t("Bỏ sửa", "Cancel edit"), action: store.cancelEdit).keyboardShortcut(.cancelAction)
                }
                .font(.callout).transition(.rise)
            }
            HStack(alignment: .bottom, spacing: 8) {
                // Một dòng thì chữ nằm đúng giữa, ngang tâm nút; nhiều dòng thì nút ở lại đáy.
                MessageField(text: $store.draft, height: $height, focused: $focused, size: 14 * scale,
                    label: store.t("Tin nhắn", "Message"), hint: hint, limit: limit,
                    focusToken: store.page == .chat ? "\(store.open ?? "")\(store.editing ?? 0)" : nil, submit: store.submit)
                    .frame(height: min(max(height, 17 * scale), limit))
                    .padding(.vertical, 6).frame(minHeight: 32)
                action(empty: empty).frame(height: max(32, 17 * scale + 12))
            }
            .padding(.leading, 16).padding([.trailing, .vertical], 6)
            .modifier(ComposerSurface(focused: focused))
            HStack(spacing: 12) {
                FolderMenu()
                if store.folder == nil, !store.usesTool { DocumentsToggle() }
                Text(store.busyElsewhere
                    ? store.t("Gearo đang trả lời ở cuộc trò chuyện khác. Đợi một chút nhé.", "Gearo is answering in another chat. One moment.")
                    : store.t("Return để gửi, Shift+Return để xuống dòng.", "Return to send, Shift+Return for a new line."))
                    .foregroundStyle(.secondary)
            }
            .font(.caption).padding(.leading, 16)
        }
        .frame(maxWidth: 760).padding(.horizontal, 24).padding(.bottom, 12).padding(.top, 4).frame(maxWidth: .infinity)
        .animation(Motion.message, value: store.editing)
    }

    private var hint: String {
        store.folder == nil
            ? store.t("Hỏi gì đó, hoặc dán nội dung cần xử lý", "Ask something, or paste text to work on")
            : store.t("Bạn muốn làm gì với các file trong thư mục?", "What should Gearo do with the files in this folder?")
    }

    /// Một nút tròn đổi hình, để Gửi và Dừng luôn ở cùng chỗ.
    private func action(empty: Bool) -> some View {
        let stop = store.writing
        return Button { stop ? store.send(.stop) : store.submit() } label: {
            Image(systemName: stop ? "stop.fill" : "arrow.up").font(.system(size: 14, weight: .semibold))
                .contentTransition(.symbolEffect(.replace)).frame(width: 32, height: 32)
        }
        .buttonStyle(RoundAction())
        .disabled(!stop && (empty || !store.canSend))
        .animation(Motion.control, value: stop)
        .accessibilityLabel(stop ? store.t("Dừng", "Stop") : store.t("Gửi", "Send"))
        .help(stop ? store.t("Dừng (⌘.)", "Stop (⌘.)") : store.t("Gửi (Return)", "Send (Return)"))
    }
}

/// Nền phẳng và một viền duy nhất. Lớp kính tự vẽ viền sáng riêng, chồng lên thành chỗ dày chỗ mỏng.
private struct ComposerSurface: ViewModifier {
    let focused: Bool

    func body(content: Content) -> some View {
        // Nút cao 32 cách mép 6, nên bo 22 là đồng tâm với nút.
        let shape = RoundedRectangle(cornerRadius: 22, style: .circular)
        content.background(.quaternary.opacity(0.5), in: shape)
            .overlay { shape.strokeBorder(.separator) }
            .overlay { shape.strokeBorder(Color.brand.opacity(0.7)).opacity(focused ? 1 : 0) }
            .animation(Motion.control, value: focused)
    }
}

/// `NSTextView` thật: bộ gõ, hoàn tác, kiểm lỗi, VoiceOver đều là của hệ thống.
/// Return chỉ tới `doCommandBy` sau khi bộ gõ đã xử lý xong, nên không bao giờ gửi chữ đang gạch chân.
struct MessageField: NSViewRepresentable {
    @Binding var text: String
    @Binding var height: CGFloat
    @Binding var focused: Bool
    let size: CGFloat
    let label: String
    /// Dòng mờ khi chưa gõ gì.
    let hint: String
    /// Cao hơn mức này thì cuộn bên trong ô.
    let limit: CGFloat
    /// Đổi giá trị thì đưa con trỏ về ô nhập. `nil` khi đang ở trang khác: nhả con trỏ ra.
    let focusToken: String?
    let submit: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeNSView(context: Context) -> NSScrollView {
        let view = FocusTextView(usingTextLayoutManager: false)
        view.delegate = context.coordinator
        view.isRichText = false
        view.allowsUndo = true
        view.insertionPointColor = NSColor(Color.brand)
        view.drawsBackground = false
        view.textContainerInset = .zero
        view.textContainer?.lineFragmentPadding = 0
        view.textContainer?.widthTracksTextView = true
        view.isVerticallyResizable = true
        view.autoresizingMask = [.width]
        view.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: .greatestFiniteMagnitude)
        view.isAutomaticQuoteSubstitutionEnabled = false
        view.isAutomaticDashSubstitutionEnabled = false
        view.isAutomaticTextReplacementEnabled = false
        view.isAutomaticSpellingCorrectionEnabled = false
        view.onFocus = { [weak c = context.coordinator] in c?.parent.focused = $0 }
        view.onResize = { [weak c = context.coordinator] in c?.measure($0) }
        let scroll = NSScrollView()
        scroll.documentView = view
        scroll.drawsBackground = false
        scroll.autohidesScrollers = true
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        guard let view = scroll.documentView as? FocusTextView else { return }
        let c = context.coordinator
        c.parent = self
        view.setAccessibilityLabel(label)
        view.hint = hint
        // Chỉ có thanh cuộn khi thật sự phải cuộn; lúc ô đang thu lại thì không.
        if scroll.hasVerticalScroller != (height > limit) { scroll.hasVerticalScroller = height > limit }
        if view.font?.pointSize != size {
            view.font = .systemFont(ofSize: size)
            c.measure(view)
        }
        // Đang gõ dở trong bộ gõ thì không đụng vào chữ.
        if view.string != text, !view.hasMarkedText() {
            view.string = text
            view.needsDisplay = true
            view.undoManager?.removeAllActions(withTarget: view.textStorage as Any)
            view.setSelectedRange(NSRange(location: (text as NSString).length, length: 0))
            c.measure(view)
        }
        if c.token != focusToken {
            c.token = focusToken
            let take = focusToken != nil
            DispatchQueue.main.async {
                guard let window = view.window else { return }
                if take { window.makeFirstResponder(view) } else if window.firstResponder === view { window.makeFirstResponder(nil) }
            }
        }
    }

    @MainActor final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: MessageField
        var token: String?
        init(_ parent: MessageField) { self.parent = parent }

        func textDidChange(_ n: Notification) {
            guard let view = n.object as? NSTextView else { return }
            parent.text = view.string
            measure(view)
        }

        func textView(_ view: NSTextView, doCommandBy selector: Selector) -> Bool {
            guard selector == #selector(NSResponder.insertNewline(_:)) else { return false }
            if (view as? FocusTextView)?.shift == true {
                view.insertNewlineIgnoringFieldEditor(nil)
            } else {
                parent.submit()
            }
            return true
        }

        func measure(_ view: NSTextView) {
            guard let layout = view.layoutManager, let box = view.textContainer else { return }
            layout.ensureLayout(for: box)
            let h = ceil(layout.usedRect(for: box).height)
            // Không đổi trạng thái SwiftUI ngay trong lúc nó đang cập nhật.
            guard abs(h - parent.height) > 0.5 else { return }
            DispatchQueue.main.async {
                // Gõ xuống dòng thì nở ngay để không che chữ; gửi xong mới thu lại từ từ.
                withAnimation(h < self.parent.height ? Motion.message : nil) { self.parent.height = h }
            }
        }
    }
}

final class FocusTextView: NSTextView {
    var onFocus: ((Bool) -> Void)?
    var onResize: ((NSTextView) -> Void)?
    /// Shift có được giữ ở phím vừa nhấn không; Return và Shift+Return tới cùng một lệnh.
    private(set) var shift = false
    var hint = "" { didSet { if hint != oldValue { needsDisplay = true } } }

    /// Vẽ ngay trong ô để dòng mờ trùng đúng chỗ với chữ sắp gõ.
    override func draw(_ dirty: NSRect) {
        super.draw(dirty)
        guard string.isEmpty, let font else { return }
        let line = NSMutableParagraphStyle()
        line.lineBreakMode = .byTruncatingTail
        (hint as NSString).draw(in: bounds, withAttributes: [.font: font, .foregroundColor: NSColor.placeholderTextColor, .paragraphStyle: line])
    }

    override func didChangeText() {
        super.didChangeText()
        needsDisplay = true
    }

    override func keyDown(with event: NSEvent) {
        shift = event.modifierFlags.contains(.shift)
        super.keyDown(with: event)
    }

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { DispatchQueue.main.async { self.onFocus?(true) } }
        return ok
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok { DispatchQueue.main.async { self.onFocus?(false) } }
        return ok
    }

    override func setFrameSize(_ size: NSSize) {
        let narrower = size.width != frame.width
        super.setFrameSize(size)
        if narrower { onResize?(self) }
    }
}
