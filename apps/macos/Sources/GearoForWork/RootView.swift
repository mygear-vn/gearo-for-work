import GearoKit
import SwiftUI

struct RootView: View {
    @Environment(Store.self) private var store
    @Environment(\.restartCore) private var restart
    @State private var link: URL?
    @Environment(Recorder.self) private var recorder

    var body: some View {
        @Bindable var store = store
        NavigationSplitView {
            Sidebar().navigationSplitViewColumnWidth(min: 200, ideal: 250, max: 360)
        } detail: {
            // Xếp chồng thay vì safeAreaInset, để nội dung cuộn không trôi dưới thanh đang ghi.
            VStack(spacing: 0) {
                if recorder.state == .recording || recorder.state == .paused { RecordingBar() }
                problem
                ZStack {
                    switch store.page {
                    case .chat: ChatPage().transition(.opacity)
                    case .documents: DocumentsPage().transition(.opacity)
                    case .models: ModelsPage().transition(.opacity)
                    case .settings: SettingsPage().transition(.opacity)
                    }
                }
                .animation(Motion.page, value: store.page)
            }
            .animation(Motion.page, value: store.error).animation(Motion.page, value: recorder.active)
        }
        .onChange(of: store.settings?.theme, initial: true) { _, theme in
            NSApp.appearance =
                switch theme {
                case .dark: NSAppearance(named: .darkAqua)
                case .light: NSAppearance(named: .aqua)
                default: nil
                }
        }
        // Đóng cửa sổ thì không còn thấy dấu hiệu đang ghi.
        .windowDismissBehavior(recorder.active ? .disabled : .automatic)
        .modifier(RecordingAlert())
        .onChange(of: store.status?.reading) { old, new in
            if new == 0, old ?? 0 > 0 { recorder.settled() }
        }
        // Liên kết do model viết ra: hỏi trước, chỉ mở web và thư.
        .environment(\.openURL, OpenURLAction { url in
            if openable(url) { link = url }
            return .handled
        })
        .alert(
            store.t("Mở liên kết trong trình duyệt?", "Open this link in your browser?"),
            isPresented: Binding { link != nil } set: { if !$0 { link = nil } }, presenting: link
        ) { url in
            Button(store.t("Mở liên kết", "Open link")) { NSWorkspace.shared.open(url) }
            Button(store.t("Không mở", "Don't open"), role: .cancel) {}
        } message: { url in
            Text(url.absoluteString + "\n\n"
                + store.t("Liên kết do model viết ra, chưa được kiểm chứng.", "The model wrote this link; it has not been checked."))
        }
        .overlay { if let fatal = store.fatal { FatalView(text: fatal) } }
        .environment(\.textScale, CGFloat(store.settings?.uiScale ?? 100) / 100)
        .onAppear(perform: Diagnostics.windowAppeared)
        .onChange(of: store.error) { _, e in if let e { announce(e) } }
    }

    @ViewBuilder private var problem: some View {
        if store.lost {
            Banner(text: store.t("Bộ xử lý dừng đột ngột. Lịch sử đã lưu vẫn còn.", "The core stopped unexpectedly. Your saved history is safe.")) {
                Button(store.t("Khởi động lại", "Restart"), action: restart)
            }
        } else if let e = store.error {
            Banner(text: e) {
                Button(store.t("Đóng", "Close"), systemImage: "xmark") { store.error = nil }.labelStyle(.iconOnly).buttonStyle(.borderless)
            }
        }
    }
}

@MainActor func announce(_ text: String) {
    AccessibilityNotification.Announcement(text).post()
}

private struct Banner<Action: View>: View {
    let text: String
    @ViewBuilder let action: Action

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.yellow).accessibilityHidden(true)
            Text(text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
            action
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(.regularMaterial)
        .overlay(alignment: .bottom) { Divider() }
        .transition(.move(edge: .top).combined(with: .opacity))
    }
}

private struct FatalView: View {
    @Environment(Store.self) private var store
    let text: String

    var body: some View {
        ContentUnavailableView {
            Label(store.t("Không mở được dữ liệu", "Could not open your data"), systemImage: "externaldrive.badge.xmark")
        } description: {
            Text(text).textSelection(.enabled)
        } actions: {
            Button(store.t("Thoát", "Quit")) { NSApp.terminate(nil) }
        }
        .background(.background)
    }
}

struct Sidebar: View {
    @Environment(Store.self) private var store
    @State private var deleting: Conversation?

    var body: some View {
        @Bindable var store = store
        // Nằm ngoài danh sách, để tên cuộc trò chuyện không cuộn xuống dưới các nút.
        VStack(spacing: 0) {
            VStack(spacing: 8) {
                WorkspaceMenu()
                Button { store.show(nil) } label: {
                    Label(store.t("Cuộc trò chuyện mới", "New chat"), systemImage: "square.and.pencil").frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent).tint(.brand).controlSize(.large)
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            List(selection: selection) {
                Section(store.t("Gần đây", "Recent")) {
                    ForEach(store.filtered) { c in
                        Text(c.title).lineLimit(1).tag(c.id).help(c.title)
                            .contextMenu { Button(store.t("Xóa…", "Delete…"), role: .destructive) { deleting = c } }
                            .swipeActions { Button(store.t("Xóa", "Delete"), role: .destructive) { deleting = c } }
                    }
                }
            }
            .overlay {
                if !store.filter.isEmpty, store.filtered.isEmpty { ContentUnavailableView.search(text: store.filter) }
            }
            VStack(alignment: .leading, spacing: 2) {
                row(store.t("Tài liệu", "Documents"), "doc.text.magnifyingglass", .documents)
                row("Models", "cpu", .models)
                row(store.t("Cài đặt", "Settings"), "gearshape", .settings)
                if let s = store.status {
                    Text(store.t("Chạy trên máy · RAM \(s.memoryUsed) / \(s.memoryTotal)", "On this Mac · RAM \(s.memoryUsed) / \(s.memoryTotal)"))
                        .font(.caption).foregroundStyle(.secondary).monospacedDigit().lineLimit(1)
                        .padding(.horizontal, 8).padding(.top, 6)
                }
            }
            .padding(10)
        }
        .searchable(text: $store.filter, placement: .sidebar, prompt: store.t("Tìm cuộc trò chuyện", "Search chats"))
        .animation(Motion.message, value: store.filtered)
        .onDeleteCommand { deleting = store.conversations.first { $0.id == store.open } }
        .confirmationDialog(
            store.t("Xóa cuộc trò chuyện này?", "Delete this chat?"),
            isPresented: Binding { deleting != nil } set: { if !$0 { deleting = nil } }, presenting: deleting
        ) { c in
            Button(store.t("Xóa cuộc trò chuyện", "Delete chat"), role: .destructive) { store.send(.deleteConversation(c.id)) }
            Button(store.t("Giữ lại", "Keep"), role: .cancel) {}
        } message: { c in
            Text(c.title + "\n" + store.t("Không khôi phục được sau khi xóa.", "This cannot be undone."))
        }
    }

    private var selection: Binding<String?> {
        Binding { store.page == .chat ? store.open : nil } set: { if let id = $0 { store.show(id) } }
    }

    private func row(_ title: String, _ icon: String, _ page: Page) -> some View {
        Button { store.page = page } label: {
            Label(title, systemImage: icon).frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 8).padding(.vertical, 6).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .background(store.page == page ? AnyShapeStyle(.quaternary) : AnyShapeStyle(.clear), in: .rect(cornerRadius: 8))
        .animation(Motion.control, value: store.page)
        .accessibilityAddTraits(store.page == page ? .isSelected : [])
    }
}
