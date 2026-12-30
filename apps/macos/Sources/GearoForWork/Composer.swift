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
        VStack(alignment: .leading, spacing: 8) {
            if store.editing != nil {
                HStack {
                    Label(store.t("Đang sửa tin đã gửi. Các tin sau nó sẽ được thay bằng câu trả lời mới.",
                        "Editing a sent message. Everything after it is replaced by the new answer."), systemImage: "pencil")
                    Spacer()
                    Button(store.t("Bỏ sửa", "Cancel edit"), action: store.cancelEdit).keyboardShortcut(.cancelAction)
                }
                .font(.callout).transition(.rise)
            }
            HStack(alignment: .bottom, spacing: 8) {
                MessageField(text: $store.draft, height: $height, focused: $focused, size: 14 * scale,
                    label: store.t("Tin nhắn", "Message"), focusToken: "\(store.open ?? "")\(store.editing ?? 0)", submit: store.submit)
                    .frame(height: min(max(height, 22 * scale), 200 * scale))
                    .overlay(alignment: .topLeading) {
                        if store.draft.isEmpty {
                            Text(store.folder == nil
                                ? store.t("Nhập câu hỏi hoặc dán nội dung cần xử lý", "Type a question or paste text to work on")
                                : store.t("Nói việc cần làm với file trong thư mục", "Say what to do with the files in the folder"))
                                .font(.system(size: 14 * scale)).foregroundStyle(.tertiary).allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                    .padding(.vertical, 6)
                action(empty: empty)
            }
            .padding(.leading, 14).padding([.trailing, .vertical], 6)
            .modifier(ComposerSurface(focused: focused))
            HStack(spacing: 12) {
                FolderMenu()
                if store.folder == nil { DocumentsToggle() }
                Text(store.busyElsewhere
                    ? store.t("Đang trả lời ở cuộc trò chuyện khác, đợi xong rồi gửi.", "Another chat is being answered. Send when it is done.")
                    : store.t("Return để gửi, Shift+Return để xuống dòng.", "Return to send, Shift+Return for a new line."))
                    .foregroundStyle(.secondary)
            }
            .font(.caption).padding(.leading, 14)
        }
        .frame(maxWidth: 760).padding(.horizontal, 24).padding(.bottom, 12).padding(.top, 4).frame(maxWidth: .infinity)
        .animation(Motion.message, value: store.editing)
    }

    /// Một nút tròn đổi hình, để Gửi và Dừng luôn ở cùng chỗ.
    private func action(empty: Bool) -> some View {
        let stop = store.writing
        return Button { stop ? store.send(.stop) : store.submit() } label: {
            Image(systemName: stop ? "stop.fill" : "arrow.up").font(.system(size: 14, weight: .semibold))
                .contentTransition(.symbolEffect(.replace)).frame(width: 20, height: 22)
        }
        .buttonStyle(.borderedProminent).tint(.brand).buttonBorderShape(.circle).controlSize(.large)
        .disabled(!stop && (empty || !store.canSend))
        .animation(Motion.control, value: stop)
        .accessibilityLabel(stop ? store.t("Dừng", "Stop") : store.t("Gửi", "Send"))
        .help(stop ? store.t("Dừng (⌘.)", "Stop (⌘.)") : store.t("Gửi (Return)", "Send (Return)"))
    }
}

private struct ComposerSurface: ViewModifier {
    let focused: Bool

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: 22)
        let ring = shape.strokeBorder(focused ? AnyShapeStyle(Color.brand) : AnyShapeStyle(.separator), lineWidth: focused ? 1.5 : 1)
        if #available(macOS 26, *) {
            content.glassEffect(.regular, in: shape).overlay(ring).animation(Motion.control, value: focused)
        } else {
            content.background(.background.secondary, in: shape).overlay(ring).animation(Motion.control, value: focused)
        }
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
    /// Đổi giá trị thì đưa con trỏ về ô nhập.
    let focusToken: String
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
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        guard let view = scroll.documentView as? FocusTextView else { return }
        let c = context.coordinator
        c.parent = self
        view.setAccessibilityLabel(label)
        if view.font?.pointSize != size {
            view.font = .systemFont(ofSize: size)
            c.measure(view)
        }
        // Đang gõ dở trong bộ gõ thì không đụng vào chữ.
        if view.string != text, !view.hasMarkedText() {
            view.string = text
            view.undoManager?.removeAllActions(withTarget: view.textStorage as Any)
            view.setSelectedRange(NSRange(location: (text as NSString).length, length: 0))
            c.measure(view)
        }
        if c.token != focusToken {
            c.token = focusToken
            DispatchQueue.main.async { view.window?.makeFirstResponder(view) }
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
            if abs(h - parent.height) > 0.5 { DispatchQueue.main.async { self.parent.height = h } }
        }
    }
}

final class FocusTextView: NSTextView {
    var onFocus: ((Bool) -> Void)?
    var onResize: ((NSTextView) -> Void)?
    /// Shift có được giữ ở phím vừa nhấn không; Return và Shift+Return tới cùng một lệnh.
    private(set) var shift = false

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
