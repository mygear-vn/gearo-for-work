import AppKit
import SwiftUI
import Testing

@testable import GearoForWork

/// Gửi sự kiện phím qua đúng đường của AppKit: cửa sổ, `keyDown`, bộ gõ, rồi tới ô nhập.
@MainActor private func press(_ text: String, code: UInt16, shift: Bool = false, in window: NSWindow) throws {
    let e = try #require(NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: shift ? .shift : [], timestamp: 0, windowNumber: window.windowNumber,
        context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
    window.sendEvent(e)
}

@MainActor @Test func returnSendsAndShiftReturnBreaksTheLine() throws {
    _ = NSApplication.shared
    var text = ""
    var sent = 0
    let field = MessageField(
        text: Binding { text } set: { text = $0 }, height: .constant(0), focused: .constant(false),
        size: 14, label: "Tin nhắn", hint: "", limit: 200, focusToken: "", submit: { sent += 1 })
    let coordinator = field.makeCoordinator()
    let view = FocusTextView(usingTextLayoutManager: false)
    view.delegate = coordinator
    let window = NSWindow(contentRect: .init(x: 0, y: 0, width: 300, height: 100), styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentView = view
    window.makeFirstResponder(view)

    view.insertText("Tiếng Việt", replacementRange: NSRange(location: NSNotFound, length: 0))
    #expect(text == "Tiếng Việt")
    try press("\r", code: 36, shift: true, in: window)
    #expect(sent == 0 && text == "Tiếng Việt\n")
    try press("\r", code: 36, in: window)
    #expect(sent == 1 && text == "Tiếng Việt\n")

    // Chữ bộ gõ đang soạn (gạch chân) rồi mới chốt.
    view.setMarkedText("đươ", selectedRange: NSRange(location: 3, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
    #expect(view.hasMarkedText())
    view.insertText("được", replacementRange: NSRange(location: NSNotFound, length: 0))
    #expect(!view.hasMarkedText() && text == "Tiếng Việt\nđược" && sent == 1)
}
