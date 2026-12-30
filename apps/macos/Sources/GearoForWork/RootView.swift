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
            Detail(link: $link)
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
        .environment(\.openURL, OpenURLAction(handler: follow))
        .alert(
            store.t("Mở liên kết trong trình duyệt?", "Open this link in your browser?"),
            isPresented: Binding { link != nil } set: { if !$0 { link = nil } }, presenting: link
        ) { url in
            Button(store.t("Mở liên kết", "Open link")) { NSWorkspace.shared.open(url) }
            Button(store.t("Không mở", "Don't open"), role: .cancel) {}
        } message: { url in
            Text(url.absoluteString + "\n\n"
                + store.t("AI viết ra liên kết này và có thể viết sai. Xem kỹ địa chỉ trước khi mở.", "AI wrote this link and may have got it wrong. Check the address before you open it."))
        }
        .overlay { if let fatal = store.fatal { FatalView(text: fatal) } }
        .onAppear(perform: Diagnostics.windowAppeared)
        .onChange(of: store.error) { _, e in if let e { announce(e) } }
    }

    private func follow(_ url: URL) -> OpenURLAction.Result {
        if openable(url) { link = url }
        return .handled
    }
}

/// Tách khỏi cửa sổ: đổi trang mà tính lại cả `NavigationSplitView` thì mất cỡ 50 ms.
private struct Detail: View {
    @Environment(Store.self) private var store
    @Environment(Recorder.self) private var recorder
    @Environment(\.restartCore) private var restart
    @Binding var link: URL?

    var body: some View {
        // Xếp chồng thay vì safeAreaInset, để nội dung cuộn không trôi dưới thanh đang ghi.
        VStack(spacing: 0) {
            if recorder.state == .recording || recorder.state == .paused { RecordingBar() }
            problem
            PageHost(page: store.page) { page in
                PageRoot(page: page).environment(store).environment(recorder).environment(\.restartCore, restart)
                    .environment(\.openURL, OpenURLAction(handler: follow))
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .navigationTitle(title).navigationSubtitle(store.page == .documents || store.page == .tasks ? store.workspace?.name ?? "" : "")
        .toolbar {
            if store.page == .chat { ToolbarItem(placement: .primaryAction) { ModelMenu() } }
            if store.page == .tasks { ToolbarItem(placement: .primaryAction) { SaveTasksButton().labelStyle(.titleAndIcon) } }
            if store.page == .documents {
                ToolbarItem(placement: .primaryAction) { RecordButton().labelStyle(.titleAndIcon) }
                ToolbarItem(placement: .primaryAction) { AddDocumentsButton().labelStyle(.titleAndIcon) }
            }
        }
        .animation(Motion.page, value: store.error).animation(Motion.page, value: recorder.active)
    }

    private func follow(_ url: URL) -> OpenURLAction.Result {
        if openable(url) { link = url }
        return .handled
    }

    private var title: String {
        switch store.page {
        case .chat: store.title
        case .documents: store.t("Tài liệu", "Documents")
        case .tools: store.t("Công cụ", "Tools")
        case .tasks: store.t("Việc cần làm", "Tasks")
        case .team: store.t("Nhóm", "Team")
        case .models: "Model"
        case .settings: store.t("Cài đặt", "Settings")
        }
    }

    @ViewBuilder private var problem: some View {
        if store.lost {
            Banner(text: store.t("Gearo gặp sự cố và đã dừng. Các cuộc trò chuyện vẫn còn nguyên.", "Gearo ran into a problem and stopped. Your chats are safe.")) {
                Button(store.t("Khởi động lại", "Restart"), action: restart)
            }
        } else if let e = store.error {
            Banner(text: e) {
                Button(store.t("Đóng", "Close"), systemImage: "xmark") { store.error = nil }.labelStyle(.iconOnly).buttonStyle(.borderless)
            }
        }
    }
}

/// Gốc của một trang trong `PageHost`; môi trường của cửa sổ không tự truyền qua khung AppKit.
private struct PageRoot: View {
    @Environment(Store.self) private var store
    let page: Page

    var body: some View {
        Group {
            switch page {
            case .chat: ChatPage()
            case .documents: DocumentsPage()
            case .tools: ToolsPage()
            case .tasks: TasksPage()
            case .team: TeamPage()
            case .models: ModelsPage()
            case .settings: SettingsPage()
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .environment(\.textScale, CGFloat(store.settings?.uiScale ?? 100) / 100)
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

    var body: some View {
        @Bindable var store = store
        // Nằm ngoài danh sách, để tên cuộc trò chuyện không cuộn xuống dưới các nút.
        VStack(spacing: 0) {
            VStack(spacing: 8) {
                WorkspaceMenu().frame(maxWidth: .infinity, alignment: .leading)
                Button { store.show(nil) } label: {
                    Label(store.t("Cuộc trò chuyện mới", "New chat"), systemImage: "square.and.pencil").frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent).tint(.brand).controlSize(.large)
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            ChatList()
            VStack(alignment: .leading, spacing: 2) {
                PageRow(title: store.t("Công cụ", "Tools"), icon: "wand.and.stars", page: .tools)
                PageRow(title: store.t("Tài liệu", "Documents"), icon: "doc.text.magnifyingglass", page: .documents)
                PageRow(title: store.t("Việc cần làm", "Tasks"), icon: "checklist", page: .tasks, count: store.tasks.count { !$0.done })
                PageRow(title: store.t("Nhóm", "Team"), icon: "person.2", page: .team, live: store.status?.team.state == .ready)
                PageRow(title: "Model", icon: "cpu", page: .models)
                PageRow(title: store.t("Cài đặt", "Settings"), icon: "gearshape", page: .settings)
                MemoryLine()
            }
            .padding(10)
        }
        .searchable(text: $store.filter, placement: .sidebar, prompt: store.t("Tìm cuộc trò chuyện", "Search chats"))
    }
}

/// Tách riêng để đổi trang không tính lại cả thanh bên.
private struct ChatList: View {
    @Environment(Store.self) private var store
    @State private var deleting: Conversation?
    @State private var renaming: Conversation?
    @State private var title = ""

    var body: some View {
        List(selection: selection) {
            Section(store.t("Gần đây", "Recent")) {
                ForEach(store.filtered) { c in
                    Text(c.title).lineLimit(1).tag(c.id).help(c.title)
                        .contextMenu {
                            Button(store.t("Đổi tên…", "Rename…")) { (title, renaming) = (c.title, c) }
                            Button(store.t("Lưu cả cuộc thành Word…", "Save the whole chat as Word…")) {
                                if let path = askSave(c.title, "docx") { store.send(.saveConversation(id: c.id, path: path)) }
                            }
                            Divider()
                            Button(store.t("Xóa…", "Delete…"), role: .destructive) { deleting = c }
                        }
                        .swipeActions { Button(store.t("Xóa", "Delete"), role: .destructive) { deleting = c } }
                }
            }
        }
        .overlay {
            if !store.filter.isEmpty, store.filtered.isEmpty { ContentUnavailableView.search(text: store.filter) }
        }
        .animation(Motion.message, value: store.filtered)
        .onDeleteCommand { deleting = store.conversations.first { $0.id == store.open } }
        .alert(store.t("Đổi tên cuộc trò chuyện", "Rename chat"), isPresented: Binding { renaming != nil } set: { if !$0 { renaming = nil } }, presenting: renaming) { c in
            TextField(store.t("Tên", "Name"), text: $title)
            Button(store.t("Đổi tên", "Rename")) { store.send(.renameConversation(id: c.id, title: title)) }.disabled(title.allSatisfy(\.isWhitespace))
            Button(store.t("Hủy", "Cancel"), role: .cancel) {}
        }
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
}

private struct MemoryLine: View {
    @Environment(Store.self) private var store

    var body: some View {
        if let s = store.status {
            Text(store.t("RAM đang dùng \(s.memoryUsed) trên \(s.memoryTotal)", "Memory \(s.memoryUsed) of \(s.memoryTotal)"))
                .font(.caption).foregroundStyle(.secondary).monospacedDigit().lineLimit(1)
                .padding(.horizontal, 8).padding(.top, 6)
        }
    }
}

private struct PageRow: View {
    @Environment(Store.self) private var store
    let title: String
    let icon: String
    let page: Page
    var count = 0
    var live = false

    var body: some View {
        let here = store.page == page
        Button { store.page = page } label: {
            HStack {
                Image(systemName: icon).frame(width: 22).accessibilityHidden(true)
                Text(title)
                Spacer(minLength: 4)
                if count > 0 { Text(count, format: .number).font(.callout).foregroundStyle(.secondary).monospacedDigit() }
                if live { Circle().fill(.green).frame(width: 8, height: 8).accessibilityLabel(store.t("đang mở", "open")) }
            }
                .padding(.horizontal, 8).padding(.vertical, 6).contentShape(.rect)
        }
        .buttonStyle(RowStyle(selected: here)).accessibilityAddTraits(here ? .isSelected : [])
    }
}
