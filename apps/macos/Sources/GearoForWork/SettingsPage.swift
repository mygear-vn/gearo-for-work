import GearoKit
import SwiftUI

struct SettingsPage: View {
    @Environment(Store.self) private var store
    @State private var showLog = false

    var body: some View {
        Form {
            if let s = store.settings {
                Section {
                    Picker(store.t("Ngôn ngữ", "Language"), selection: bind(s.lang) { .lang($0) }) {
                        Text("Tiếng Việt").tag(Lang.vi)
                        Text("English").tag(Lang.en)
                    }
                    Picker(store.t("Màu nền", "Appearance"), selection: bind(s.theme) { .theme($0) }) {
                        Text(store.t("Tối", "Dark")).tag(Theme.dark)
                        Text(store.t("Sáng", "Light")).tag(Theme.light)
                        Text(store.t("Theo hệ thống", "Match system")).tag(Theme.system)
                    }
                    Picker(store.t("Cỡ chữ trò chuyện", "Chat text size"), selection: bind(s.uiScale) { .uiScale($0) }) {
                        ForEach([100, 125, 150, 200], id: \.self) { Text("\($0)%").tag($0) }
                    }
                }
                Section(store.t("Mạng", "Network")) {
                    Toggle(isOn: bind(s.offlineLock) { .offlineLock($0) }) {
                        Text(store.t("Khóa ngoại tuyến", "Offline lock"))
                        Text(store.t("Chặn mọi kết nối ra ngoài, gồm cả tải model và mở cho nhóm. Trò chuyện vẫn dùng bình thường.",
                            "Blocks every outside connection, including model downloads and team access. Chat keeps working."))
                    }
                }
                Section(store.t("Trả lời", "Answers")) {
                    Picker(selection: bind(s.contextTokens) { .contextTokens($0) }) {
                        ForEach([4096, 8192, 16384, 32768], id: \.self) { Text(verbatim: "\($0) token").tag($0) }
                    } label: {
                        Text(store.t("Trí nhớ trong cuộc trò chuyện", "Chat memory"))
                        Text(store.t("Càng lớn thì đọc lại được càng nhiều tin và tài liệu, nhưng tốn RAM hơn. Áp dụng từ tin nhắn sau.",
                            "A larger value lets Gearo reread more messages and documents but uses more RAM. Applies from the next message."))
                    }
                    Toggle(isOn: bind(s.thinking) { .thinking($0) }) {
                        Text(store.t("Nghĩ kỹ trước khi trả lời", "Think before answering"))
                        Text(store.t("Hợp với câu hỏi khó. Trả lời sẽ chậm hơn.", "Good for hard questions. Answers take longer."))
                    }
                }
                Section {
                    LabeledContent {
                        Button(store.t("Xuất CSV…", "Export CSV…")) { export() }
                        Button(showLog ? store.t("Ẩn", "Hide") : store.t("Xem", "Show")) {
                            if !showLog { store.send(.loadAudit) }
                            showLog.toggle()
                        }
                        .accessibilityLabel(showLog ? store.t("Ẩn nhật ký", "Hide the log") : store.t("Xem nhật ký", "Show the log"))
                    } label: {
                        Text(store.t("Nhật ký hoạt động", "Activity log"))
                        Text(store.t("Ghi lại các lần tải, thêm hay xóa tài liệu, mở cho nhóm và đổi khóa ngoại tuyến. Nhật ký chỉ nằm trên máy này. Trong đó có tên file, không có nội dung trò chuyện.",
                            "Records downloads, documents added or removed, team access and offline lock changes. It stays on this Mac and holds file names, never chat text."))
                    }
                    if showLog {
                        ForEach(store.audit.indices, id: \.self) { i in
                            let e = store.audit[i]
                            LabeledContent {
                                Text(Date(timeIntervalSince1970: TimeInterval(e.at)), format: .dateTime.day().month().hour().minute().second())
                                    .monospacedDigit()
                            } label: {
                                Text(e.action)
                                Text(e.detail).textSelection(.enabled)
                            }
                        }
                    }
                } footer: {
                    Text("Gearo for Work " + (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""))
                }
            }
        }
        .formStyle(.grouped)
        .animation(Motion.page, value: showLog)
    }

    private func export() {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "gearo-nhat-ky.csv"
        panel.allowedContentTypes = [.commaSeparatedText]
        if panel.runModal() == .OK, let url = panel.url { store.send(.exportAudit(url.path)) }
    }

    /// Giá trị luôn là cái lõi đã lưu; bấm chỉ gửi yêu cầu đổi.
    private func bind<T: Sendable>(_ value: T, _ change: @escaping (T) -> Command.Change) -> Binding<T> {
        Binding { value } set: { store.send(.change(change($0))) }
    }
}
