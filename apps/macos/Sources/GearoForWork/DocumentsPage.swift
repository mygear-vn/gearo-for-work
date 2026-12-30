import AppKit
import GearoKit
import SwiftUI
import UniformTypeIdentifiers

/// Các loại file lõi đọc được, xem `EXTENSIONS`, `IMAGES` và `RECORDINGS` trong `gfw_documents`.
private let readable: [UTType] =
    [.folder] + ["pdf", "docx", "xlsx", "xls", "ods", "pptx", "txt", "md", "csv", "png", "jpg", "heic", "tiff", "webp",
        "m4a", "mp3", "wav", "aac", "aiff", "caf", "flac", "mp4", "mov", "m4v"].compactMap { UTType(filenameExtension: $0) }

struct DocumentsPage: View {
    @Environment(Store.self) private var store
    @State private var deleting: Document?
    @State private var targeted = false

    var body: some View {
        Group {
            if store.documents.isEmpty, reading == 0 { empty } else { list }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .dropDestination(for: URL.self) { urls, _ in
            let files = urls.filter(\.isFileURL)
            if !files.isEmpty { store.send(.addDocuments(files.map(\.path))) }
            return !files.isEmpty
        } isTargeted: { targeted = $0 }
        .overlay {
            if targeted {
                RoundedRectangle(cornerRadius: 12).strokeBorder(.tint, lineWidth: 3).padding(6).allowsHitTesting(false).transition(.opacity)
            }
        }
        .animation(Motion.control, value: targeted)
        .animation(Motion.message, value: store.documents)
        .sheet(item: Binding { store.viewing } set: { store.viewing = $0 }) { TextSheet(document: $0) }
        .sheet(item: Binding { store.comparison } set: { store.comparison = $0 }) { ComparisonSheet(comparison: $0) }
        .confirmationDialog(
            deleting.map { store.t("Gỡ \($0.name)?", "Remove \($0.name)?") } ?? "",
            isPresented: Binding { deleting != nil } set: { if !$0 { deleting = nil } }, presenting: deleting
        ) { d in
            Button(store.t("Gỡ tài liệu", "Remove document"), role: .destructive) { store.send(.deleteDocument(d.id)) }
            Button(store.t("Giữ lại", "Keep"), role: .cancel) {}
        } message: { _ in
            Text(store.t("File gốc trên máy được giữ nguyên. Câu trả lời cũ vẫn giữ các đoạn đã trích.",
                "The original file stays on your Mac. Earlier answers keep the passages they quoted."))
        }
    }

    private var reading: Int { store.status?.reading ?? 0 }

    /// Tiến độ của bản quét. Trang đầu trên một máy mới chậm vì macOS phải chuẩn bị bộ nhận dạng.
    private var scan: String? {
        if let t = store.status?.readingTime, t.count == 2 {
            if t[1] == 0 { return store.t("Đang nghe bản ghi âm…", "Listening to the recording…") }
            return store.t("Đang nghe bản ghi âm: \(clock(t[0])) trong \(clock(t[1]))", "Listening to the recording: \(clock(t[0])) of \(clock(t[1]))")
        }
        guard let p = store.status?.readingPage, p.count == 2 else { return nil }
        if p[0] == 0 { return store.t("Đang chuẩn bị nhận dạng chữ. Lần đầu có thể mất một đến hai phút.", "Preparing text recognition. The first time can take a minute or two.") }
        return store.t("Đang nhận dạng chữ: xong \(p[0]) trong \(p[1]) trang", "Recognising text: \(p[0]) of \(p[1]) pages done")
    }

    private var empty: some View {
        ContentUnavailableView {
            Label(store.t("Hỏi về tài liệu của bạn", "Ask questions about your documents"), systemImage: "doc.text.magnifyingglass")
        } description: {
            Text(store.t(
                "Kéo file hoặc thư mục vào đây rồi hỏi. Gearo đọc được PDF, bản quét, ảnh chụp, file Office và ghi âm cuộc họp. Câu trả lời ghi rõ lấy từ trang nào, phút nào.",
                "Drop files or folders here, then ask. Gearo reads PDFs, scans, photos, Office files and meeting recordings. Answers say which page or minute they came from."))
        } actions: {
            Button(store.t("Chọn file hoặc thư mục…", "Choose files or folders…"), action: choose)
                .buttonStyle(.borderedProminent).tint(.brand).controlSize(.large)
            RecordButton().controlSize(.large)
        }
    }

    private var list: some View {
        Form {
            if reading > 0 {
                HStack(spacing: 10) {
                    ProgressView().controlSize(.small).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(store.t("Đang đọc, còn \(reading) file", "Reading, \(reading) files left")).monospacedDigit().contentTransition(.numericText())
                        if let scan { Text(scan).font(.callout).foregroundStyle(.secondary).monospacedDigit() }
                    }
                    Spacer()
                    Button(store.t("Dừng", "Stop")) { store.send(.stopReading) }
                        .help(store.t("Bỏ các file chưa đọc xong. File đã đọc vẫn còn.", "Skip the files that are not finished. Files already read stay."))
                }
                .animation(Motion.control, value: reading)
            }
            Section {
                ForEach(store.documents) { row($0) }
            } footer: {
                Text(store.t("Sửa file gốc xong thì chọn Đọc lại file để Gearo cập nhật. Chữ lấy từ bản quét, ảnh và ghi âm có thể sai, hãy đối chiếu với bản gốc.",
                    "After changing a file, choose Read the file again to update it. Text from scans, photos and recordings can contain mistakes, so check it against the original."))
            }
        }
        .formStyle(.grouped)
    }

    private func row(_ d: Document) -> some View {
        LabeledContent {
            let task = d.recording ? store.t("Viết biên bản", "Write minutes") : store.t("Tóm tắt", "Summarise")
            Button(task) { store.digest(d) }.disabled(!store.canSend).accessibilityLabel("\(task): \(d.name)")
                .help(!store.ready ? store.t("Cần chọn một model trước.", "Choose a model first.")
                    : d.recording ? store.t("Tóm tắt cuộc họp, quyết định và việc cần làm từ bản ghi này.", "Summary, decisions and action items from this recording.")
                    : store.t("Tóm tắt cả tài liệu, kèm số trang để đối chiếu.", "Summarise the whole document, with page numbers to check."))
            Button(store.t("Mở", "Open")) { openFile(d.path) }.accessibilityLabel(store.t("Mở \(d.name)", "Open \(d.name)"))
            Menu(store.t("Thao tác khác với \(d.name)", "More for \(d.name)"), systemImage: "ellipsis") { actions(d) }
                .labelStyle(.iconOnly).menuIndicator(.hidden).fixedSize().help(store.t("Thao tác khác", "More"))
        } label: {
            HStack(spacing: 10) {
                // Biểu tượng theo loại file, không chạm vào file gốc.
                Image(nsImage: NSWorkspace.shared.icon(for: UTType(filenameExtension: (d.name as NSString).pathExtension) ?? .data))
                    .resizable().frame(width: 28, height: 28).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(d.name).lineLimit(1).truncationMode(.middle)
                    Text(store.t("\(d.size), \(d.chunks) đoạn", "\(d.size), \(d.chunks) passages")).font(.callout).foregroundStyle(.secondary)
                }
            }
        }
        .help(d.path)
        .contextMenu { actions(d) }
    }

    @ViewBuilder private func actions(_ d: Document) -> some View {
        Menu(store.t("So với bản cũ", "Compare with an older version")) {
            ForEach(store.documents.filter { $0.id != d.id }) { old in Button(old.name) { store.send(.compare(old: old.id, new: d.id)) } }
        }
        .disabled(store.documents.count < 2)
        Button(store.t("Xem chữ đã đọc", "Read the extracted text")) { store.send(.readDocument(d.id)) }
        Button(store.t("Đọc lại file", "Read the file again")) { store.send(.addDocuments([d.path])) }
        Button(store.t("Hiện trong Finder", "Show in Finder")) { NSWorkspace.shared.activateFileViewerSelecting([URL(filePath: d.path)]) }
        Divider()
        Button(store.t("Gỡ…", "Remove…"), role: .destructive) { deleting = d }
    }

    private func choose() { chooseDocuments(store) }
}

/// 754 thành "12:34", từ một giờ thì "1:02:05".
func clock(_ s: Int) -> String {
    let rest = String(format: "%02d", s % 60)
    return s >= 3600 ? "\(s / 3600):" + String(format: "%02d", s / 60 % 60) + ":" + rest : "\(s / 60):" + rest
}

/// Chữ máy đã đọc hoặc nghe được, để đối chiếu với file gốc.
struct TextSheet: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    let document: DocumentText

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(document.name).font(.headline).lineLimit(1).truncationMode(.middle).accessibilityAddTraits(.isHeader)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    ForEach(Array(document.parts.enumerated()), id: \.offset) { _, p in
                        VStack(alignment: .leading, spacing: 3) {
                            if !p.place.isEmpty { Text(p.place).font(.callout).foregroundStyle(.secondary).monospacedDigit() }
                            Text(p.text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
                .padding(.vertical, 4)
            }
            HStack {
                Button(store.t("Sao chép toàn bộ", "Copy all")) {
                    copy(document.parts.map { "\($0.place)\n\($0.text)" }.joined(separator: "\n\n"), store)
                }
                Spacer()
                Button(store.t("Đóng", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(20).frame(width: 620, height: 560)
    }
}

@MainActor private func chooseDocuments(_ store: Store) {
    let panel = NSOpenPanel()
    (panel.allowsMultipleSelection, panel.canChooseDirectories, panel.allowedContentTypes) = (true, true, readable)
    panel.prompt = store.t("Thêm", "Add")
    if panel.runModal() == .OK { store.send(.addDocuments(panel.urls.map(\.path))) }
}

/// File có thể đã bị dời hoặc xóa sau khi thêm.
@MainActor private func openFile(_ path: String) {
    if !NSWorkspace.shared.open(URL(filePath: path)) { NSSound.beep() }
}

/// Ở thanh công cụ của trang Tài liệu.
struct AddDocumentsButton: View {
    @Environment(Store.self) private var store

    var body: some View {
        Button(store.t("Thêm tài liệu…", "Add documents…"), systemImage: "plus") { chooseDocuments(store) }
    }
}

/// Công tắc dưới ô nhập: câu hỏi có được tìm trong tài liệu không.
struct DocumentsToggle: View {
    @Environment(Store.self) private var store

    var body: some View {
        if store.documents.isEmpty {
            Button(store.t("Thêm tài liệu", "Add documents"), systemImage: "paperclip") { chooseDocuments(store); store.page = .documents }
                .buttonStyle(.borderless)
        } else {
            Toggle(isOn: Binding { store.asksDocuments } set: { store.send(.change(.useDocuments($0))) }) {
                Text(store.t("Tìm trong \(store.documents.count) tài liệu", "Search \(store.documents.count) documents"))
            }
            .toggleStyle(.checkbox)
        }
    }
}

/// Nguồn của câu trả lời. Bấm để xem đúng đoạn model đã đọc.
struct SourcesView: View {
    @Environment(Store.self) private var store
    let sources: [Source]
    @State private var shown: Int?

    var body: some View {
        let cited = sources.filter(\.cited)
        VStack(alignment: .leading, spacing: 6) {
            if sources.isEmpty {
                note(store.t("Không tìm thấy đoạn nào liên quan trong tài liệu.", "No matching passage was found in your documents."))
            } else {
                if cited.isEmpty {
                    note(store.t("Câu trả lời không dẫn nguồn. Đây là các đoạn đã đọc, hãy tự đối chiếu:",
                        "The answer cites no source. These are the passages it read; check them yourself:"))
                }
                ForEach(cited.isEmpty ? sources : cited, content: chip)
            }
        }
        .padding(.top, 2)
        .accessibilityElement(children: .contain).accessibilityLabel(store.t("Nguồn", "Sources"))
    }

    private func note(_ text: String) -> some View { Text(text).font(.callout).foregroundStyle(.secondary) }

    private func chip(_ s: Source) -> some View {
        Button { shown = s.number } label: {
            HStack(spacing: 6) {
                Text("\(s.number)").font(.caption.bold()).monospacedDigit().frame(minWidth: 18, minHeight: 18).background(.quaternary, in: .rect(cornerRadius: 5))
                Text(s.place.isEmpty ? s.name : "\(s.name), \(s.place)").font(.callout).lineLimit(1).truncationMode(.middle)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(store.t("Nguồn \(s.number): \(s.name), \(s.place)", "Source \(s.number): \(s.name), \(s.place)"))
        .popover(isPresented: Binding { shown == s.number } set: { if !$0 { shown = nil } }, arrowEdge: .trailing) {
            VStack(alignment: .leading, spacing: 10) {
                Text(s.name).font(.headline)
                if !s.place.isEmpty { Text(s.place).font(.callout).foregroundStyle(.secondary) }
                ScrollView { Text(s.text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }.frame(maxHeight: 280)
                Button(store.t("Mở tài liệu", "Open document")) { openFile(s.path) }
            }
            .padding(16).frame(width: 380)
        }
    }
}

/// Đổi, tạo, đặt lại tên hoặc xóa không gian làm việc.
struct WorkspaceMenu: View {
    @Environment(Store.self) private var store
    @State private var naming: Naming?
    @State private var name = ""
    @State private var deleting = false

    private enum Naming { case new, rename }

    var body: some View {
        Menu {
            Picker(store.t("Không gian làm việc", "Workspace"), selection: Binding { store.settings?.workspace ?? "" } set: { store.select(workspace: $0) }) {
                ForEach(store.workspaces) { Text($0.name).tag($0.id) }
            }
            .pickerStyle(.inline)
            Divider()
            Button(store.t("Tạo không gian…", "New workspace…")) { (name, naming) = ("", .new) }
            Button(store.t("Đổi tên…", "Rename…")) { (name, naming) = (store.workspace?.name ?? "", .rename) }
            Button(store.t("Xóa không gian…", "Delete workspace…"), role: .destructive) { deleting = true }.disabled(store.workspaces.count < 2)
        } label: {
            Label(store.workspace?.name ?? "", systemImage: "square.stack").lineLimit(1)
        }
        .accessibilityLabel(store.t("Không gian làm việc", "Workspace")).accessibilityValue(store.workspace?.name ?? "")
        .help(store.t("Mỗi không gian có cuộc trò chuyện và tài liệu riêng.", "Each workspace has its own chats and documents."))
        .alert(
            naming == .rename ? store.t("Đổi tên không gian", "Rename workspace") : store.t("Không gian làm việc mới", "New workspace"),
            isPresented: Binding { naming != nil } set: { if !$0 { naming = nil } }, presenting: naming
        ) { mode in
            TextField(store.t("Ví dụ: Pháp chế", "For example: Legal"), text: $name)
            Button(mode == .new ? store.t("Tạo", "Create") : store.t("Đổi tên", "Rename")) {
                if mode == .new { store.send(.createWorkspace(name)) } else if let id = store.workspace?.id { store.send(.renameWorkspace(id: id, name: name)) }
            }
            .disabled(name.allSatisfy(\.isWhitespace))
            Button(store.t("Hủy", "Cancel"), role: .cancel) {}
        } message: { _ in
            Text(store.t("Mỗi không gian có cuộc trò chuyện và tài liệu riêng.", "Each workspace has its own chats and documents."))
        }
        .confirmationDialog(store.t("Xóa không gian \(store.workspace?.name ?? "")?", "Delete the workspace \(store.workspace?.name ?? "")?"), isPresented: $deleting) {
            Button(store.t("Xóa không gian", "Delete workspace"), role: .destructive) { if let id = store.workspace?.id { store.send(.deleteWorkspace(id)) } }
            Button(store.t("Giữ lại", "Keep"), role: .cancel) {}
        } message: {
            Text(store.t("Xóa \(store.conversations.count) cuộc trò chuyện và gỡ \(store.documents.count) tài liệu bên trong. Không khôi phục được. File gốc trên máy được giữ nguyên.",
                "This deletes \(store.conversations.count) chats and removes \(store.documents.count) documents. It cannot be undone. Original files stay on your Mac."))
        }
    }
}
