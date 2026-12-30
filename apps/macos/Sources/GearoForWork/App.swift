import AppKit
import GearoKit
import SwiftUI

@main
struct GearoApp: App {
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate

    var body: some Scene {
        Window("Gearo for Work", id: "main") {
            RootView()
                .environment(delegate.store)
                .environment(delegate.recorder)
                .environment(\.restartCore) { delegate.start() }
                .frame(minWidth: 760, minHeight: 520)
        }
        .defaultSize(width: 1200, height: 800)
        .commands { AppCommands(store: delegate.store, recorder: delegate.recorder) }
    }
}

// Viết tay thay cho `@Entry`, vì macro đó cần Xcode.
private struct RestartCoreKey: EnvironmentKey {
    static let defaultValue: @MainActor @Sendable () -> Void = {}
}

/// macOS không có cỡ chữ động toàn hệ thống, nên cỡ chữ trò chuyện là một cài đặt của ứng dụng.
private struct TextScaleKey: EnvironmentKey {
    static let defaultValue: CGFloat = 1
}

extension EnvironmentValues {
    var restartCore: @MainActor @Sendable () -> Void {
        get { self[RestartCoreKey.self] }
        set { self[RestartCoreKey.self] = newValue }
    }
    var textScale: CGFloat {
        get { self[TextScaleKey.self] }
        set { self[TextScaleKey.self] = newValue }
    }
}

extension Color {
    /// Đỏ MYGEAR; chữ trắng trên nền này đạt tương phản 5,3:1.
    static let brand = Color(red: 0xD0 / 255, green: 0x29 / 255, blue: 0x15 / 255)
    /// Đỏ dùng cho chữ và biểu tượng; sáng hơn trên nền tối để vẫn đọc được.
    static let brandText = Color(nsColor: NSColor(name: nil) { a in
        a.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? NSColor(red: 1, green: 0.54, blue: 0.47, alpha: 1) : NSColor(red: 0.7, green: 0.125, blue: 0.06, alpha: 1)
    })
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let store = Store()
    let recorder = Recorder()
    private var core: Core?

    func applicationDidFinishLaunching(_: Notification) {
        NSWindow.allowsAutomaticWindowTabbing = false
        recorder.deliver = { [store] in store.send(.addRecording(path: $0, workspace: $1)) }
        start()
        #if GEARO_BENCH
            Diagnostics.ask(store)
        #endif
    }

    func start() {
        // Lõi nằm cạnh file chạy trong gói ứng dụng, được ký cùng.
        guard let exe = Bundle.main.executableURL?.deletingLastPathComponent().appending(path: "gearo-core") else { return }
        do {
            let core = try Core(executable: exe)
            self.core = core
            store.connect(core)
            recorder.recover()
        } catch {
            store.apply(.fatal(store.t("Không mở được bộ xử lý: ", "Could not start the core: ") + error.localizedDescription))
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { true }

    /// Đợi lõi ghi nốt câu trả lời dở và tắt engine rồi mới thoát.
    func applicationShouldTerminate(_ app: NSApplication) -> NSApplication.TerminateReply {
        if recorder.active {
            let alert = NSAlert()
            alert.messageText = store.t("Đang ghi âm. Dừng và thoát?", "Recording is in progress. Stop and quit?")
            alert.informativeText = store.t("Bản ghi được lưu lại. Lần mở sau Gearo sẽ chuyển nó thành chữ.",
                "The recording is saved. Gearo will turn it into text the next time you open it.")
            alert.addButton(withTitle: store.t("Dừng ghi và thoát", "Stop and quit"))
            alert.addButton(withTitle: store.t("Ghi tiếp", "Keep recording"))
            guard alert.runModal() == .alertFirstButtonReturn else {
                // Đang ghi thì cửa sổ phải còn đó để thấy và dừng được.
                NSApp.windows.first(where: \.canBecomeMain)?.makeKeyAndOrderFront(nil)
                return .terminateCancel
            }
            recorder.stop(deliver: false)
        }
        guard let core else { return .terminateNow }
        store.willClose()
        self.core = nil
        DispatchQueue.global().async {
            core.shutdown()
            // Không dùng DispatchQueue.main: lúc này AppKit chạy vòng lặp kiểu modal.
            RunLoop.main.perform(inModes: [.common, .modalPanel]) {
                MainActor.assumeIsolated { NSApp.reply(toApplicationShouldTerminate: true) }
            }
            CFRunLoopWakeUp(CFRunLoopGetMain())
        }
        return .terminateLater
    }
}

struct AppCommands: Commands {
    let store: Store
    let recorder: Recorder

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button(store.t("Cuộc trò chuyện mới", "New chat")) { store.show(nil) }.keyboardShortcut("n")
            Divider()
            if recorder.active {
                Button(store.t("Dừng và lưu bản ghi", "Stop and save the recording")) { recorder.finish(store) }.keyboardShortcut("r", modifiers: [.command, .shift])
            } else {
                Button(store.t("Ghi âm cuộc họp", "Record a meeting")) { recorder.begin(store) }
                    .keyboardShortcut("r", modifiers: [.command, .shift]).disabled(!Recorder.supported || store.settings == nil)
            }
            Button(store.t("Mở thư mục ghi âm", "Open the recordings folder")) { recorder.showFolder() }
        }
        CommandGroup(replacing: .appSettings) {
            Button(store.t("Cài đặt…", "Settings…")) { store.page = .settings }.keyboardShortcut(",")
        }
        CommandGroup(after: .sidebar) {
            Button(store.t("Trò chuyện", "Chat")) { store.page = .chat }.keyboardShortcut("1")
            Button(store.t("Công cụ", "Tools")) { store.page = .tools }.keyboardShortcut("2")
            Button(store.t("Tài liệu", "Documents")) { store.page = .documents }.keyboardShortcut("3")
            Button(store.t("Việc cần làm", "Tasks")) { store.page = .tasks }.keyboardShortcut("4")
            Button(store.t("Nhóm", "Team")) { store.page = .team }.keyboardShortcut("5")
            Button("Model") { store.page = .models }.keyboardShortcut("6")
            Divider()
            Button(store.t("Dừng trả lời", "Stop answering")) { store.send(.stop) }
                .keyboardShortcut(".").disabled(!store.writing)
        }
    }
}
