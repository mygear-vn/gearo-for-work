import GearoKit
import SwiftUI
import UniformTypeIdentifiers

/// Dưới ô nhập: thư mục đang giao cho trợ lý, hoặc nút để giao.
struct FolderMenu: View {
    @Environment(Store.self) private var store

    var body: some View {
        if let folder = store.folder {
            Menu {
                Button(store.t("Hiện trong Finder", "Show in Finder")) { NSWorkspace.shared.open(URL(filePath: folder)) }
                Button(store.t("Đổi thư mục…", "Change folder…")) { choose() }
                Divider()
                Button(store.t("Thôi giao thư mục này", "Stop using this folder")) { store.send(.chooseFolder(nil)) }
            } label: {
                Label(URL(filePath: folder).lastPathComponent, systemImage: "folder.fill").lineLimit(1)
            }
            .menuStyle(.borderlessButton).fixedSize().disabled(store.status?.generating != nil)
            .accessibilityLabel(store.t("Thư mục đang giao", "Folder in use")).accessibilityValue(URL(filePath: folder).lastPathComponent)
            .help(store.t("Trợ lý đọc file trong thư mục này và hỏi bạn trước mỗi thay đổi.",
                "The assistant reads files in this folder and asks you before every change."))
        } else {
            Button(store.t("Giao thư mục", "Use a folder"), systemImage: "folder", action: choose)
                .buttonStyle(.borderless).disabled(store.status?.generating != nil)
                .help(store.t("Để trợ lý đọc, sắp xếp và tạo file trong một thư mục. Mỗi thay đổi đều hỏi bạn trước.",
                    "Let the assistant read, organise and create files in one folder. It asks before every change."))
        }
    }

    private func choose() {
        let panel = NSOpenPanel()
        (panel.canChooseDirectories, panel.canChooseFiles, panel.canCreateDirectories) = (true, false, true)
        panel.prompt = store.t("Giao thư mục", "Use folder")
        panel.message = store.t("Trợ lý đọc được mọi file trong thư mục này. Mỗi lần chuyển, đổi tên hay tạo file đều hỏi bạn trước.",
            "The assistant can read every file in this folder. It asks before moving, renaming or creating a file.")
        if panel.runModal() == .OK, let url = panel.url { store.send(.chooseFolder(url.path)) }
    }
}

/// Việc trợ lý đã làm hoặc xin làm với file trong một câu trả lời.
struct StepsView: View {
    @Environment(Store.self) private var store
    let item: MessageItem
    let steps: [Step]
    /// Các việc người dùng bỏ chọn trước khi cho phép.
    @State private var skipped: Set<Int> = []

    var body: some View {
        let waiting = steps.filter { $0.state == .waiting }
        let changed = steps.contains { $0.kind != .read && $0.state == .done }
        VStack(alignment: .leading, spacing: 10) {
            ForEach(steps.filter { $0.state != .waiting }) { StepRow(step: $0) }
            if !waiting.isEmpty { request(waiting).transition(.rise) }
            if changed, item.state != .streaming {
                Button(store.t("Hoàn tác thay đổi file", "Undo file changes"), systemImage: "arrow.uturn.backward") { store.send(.undo(item.id)) }
                    .controlSize(.small)
            }
        }
        .animation(Motion.message, value: steps)
        .accessibilityElement(children: .contain).accessibilityLabel(store.t("Việc với file", "File work"))
    }

    private func request(_ waiting: [Step]) -> some View {
        let allowed = waiting.map(\.number).filter { !skipped.contains($0) }
        return VStack(alignment: .leading, spacing: 12) {
            Text(waiting.count == 1
                ? store.t("Cho phép thay đổi này?", "Allow this change?")
                : store.t("Cho phép \(waiting.count) thay đổi này?", "Allow these \(waiting.count) changes?"))
                .font(.headline).accessibilityAddTraits(.isHeader)
            ForEach(waiting) { step in
                if waiting.count > 1 {
                    Toggle(isOn: Binding { !skipped.contains(step.number) } set: { on in
                        if on { skipped.remove(step.number) } else { skipped.insert(step.number) }
                    }) { StepRow(step: step) }
                    .toggleStyle(.checkbox)
                } else {
                    StepRow(step: step, open: true)
                }
            }
            HStack {
                Button(allowed.count == waiting.count
                    ? store.t("Cho phép", "Allow") : store.t("Cho phép \(allowed.count) việc đã chọn", "Allow \(allowed.count) selected")) {
                    decide(allowed)
                }
                .buttonStyle(.borderedProminent).tint(.brand).disabled(allowed.isEmpty)
                Button(store.t("Không cho phép", "Don't allow")) { decide([]) }
            }
        }
        .padding(14).frame(maxWidth: .infinity, alignment: .leading)
        .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Color.brand.opacity(0.6)))
        .onAppear { announce(store.t("Trợ lý xin phép thay đổi file", "The assistant asks to change files")) }
    }

    private func decide(_ allow: [Int]) {
        store.send(.decide(message: item.id, allow: allow))
        skipped = []
    }
}

private struct StepRow: View {
    @Environment(Store.self) private var store
    @Environment(\.textScale) private var scale
    let step: Step
    @State var open = false

    private var icon: String {
        switch (step.state, step.kind) {
        case (.failed, _): "exclamationmark.triangle"
        case (.refused, _), (.cancelled, _): "minus.circle"
        case (.undone, _): "arrow.uturn.backward"
        case (_, .read): "doc.text.magnifyingglass"
        case (_, .move): "arrow.right.doc.on.clipboard"
        case (_, .excel): "tablecells"
        case (_, .word), (_, .note): "doc.badge.plus"
        }
    }

    private var title: String {
        let from = step.path, to = step.to ?? ""
        let into = (to as NSString).deletingLastPathComponent
        // Cùng thư mục thì là đổi tên.
        let renamed = (from as NSString).deletingLastPathComponent == (to as NSString).deletingLastPathComponent
        return switch step.kind {
        case .read: step.state == .running ? store.t("Đang đọc \(from)", "Reading \(from)") : store.t("Đọc \(from)", "Read \(from)")
        case .move where renamed:
            store.t("Đổi tên \(from) thành \((to as NSString).lastPathComponent)", "Rename \(from) to \((to as NSString).lastPathComponent)")
        case .move where (from as NSString).lastPathComponent == (to as NSString).lastPathComponent:
            into.isEmpty ? store.t("Chuyển \(from) ra ngoài thư mục con", "Move \(from) out of its subfolder")
                : store.t("Chuyển \(from) vào thư mục \(into)", "Move \(from) into \(into)")
        case .move: store.t("Chuyển \(from) vào \(to)", "Move \(from) to \(to)")
        case .word: store.t("Tạo văn bản Word \(from)", "Create Word document \(from)")
        case .excel: store.t("Tạo bảng tính Excel \(from)", "Create Excel sheet \(from)")
        case .note: store.t("Tạo ghi chú \(from)", "Create note \(from)")
        }
    }

    private var note: String? {
        if let problem = step.problem { return problem }
        return switch step.state {
        case .refused: store.t("Bạn không cho phép.", "You did not allow this.")
        case .cancelled: store.t("Chưa làm.", "Not done.")
        case .undone: store.t("Đã hoàn tác.", "Undone.")
        case .done where step.partial: store.t("File dài, chỉ đọc được phần đầu.", "Long file: only the first part was read.")
        default: nil
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: icon).contentTransition(.symbolEffect(.replace)).foregroundStyle(step.state == .failed ? AnyShapeStyle(.orange) : AnyShapeStyle(.secondary)).frame(width: 18)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.system(size: 13 * scale)).foregroundStyle(step.state == .waiting ? .primary : .secondary).textSelection(.enabled)
                    if let note { Text(note).font(.callout).foregroundStyle(.secondary) }
                    HStack(spacing: 12) {
                        if step.content != nil {
                            Button(open ? store.t("Ẩn nội dung", "Hide content") : store.t("Xem nội dung", "Show content")) { withAnimation(Motion.message) { open.toggle() } }
                        }
                        if step.state == .done, step.kind != .read {
                            if step.kind != .move { Button(store.t("Mở", "Open")) { reveal { NSWorkspace.shared.open($0) } } }
                            Button(store.t("Hiện trong Finder", "Show in Finder")) {
                                reveal { NSWorkspace.shared.activateFileViewerSelecting([$0]); return true }
                            }
                        }
                    }
                    .buttonStyle(.link).font(.callout)
                }
            }
            if open, let content = step.content {
                ScrollView { MarkdownView(text: MarkdownStream(content)).padding(12) }
                    .frame(maxHeight: 320).fixedSize(horizontal: false, vertical: true)
                    .background(.background, in: .rect(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(.separator)).padding(.leading, 26)
            }
        }
        .accessibilityElement(children: .contain)
    }

    /// File có thể đã bị dời sau đó.
    private func reveal(_ show: (URL) -> Bool) {
        let url = URL(filePath: step.file)
        if !FileManager.default.fileExists(atPath: url.path) || !show(url) { NSSound.beep() }
    }
}

/// Lưu câu trả lời thành file Word.
@MainActor func saveAsWord(_ item: MessageItem, _ store: Store) {
    guard let open = store.open else { return }
    let panel = NSSavePanel()
    let name = store.title.replacing("/", with: "-").replacing(":", with: "-").trimmingCharacters(in: CharacterSet(charactersIn: "….  "))
    panel.nameFieldStringValue = (name.isEmpty ? "Gearo" : name) + ".docx"
    panel.allowedContentTypes = [UTType(filenameExtension: "docx") ?? .data]
    if panel.runModal() == .OK, let url = panel.url { store.send(.saveAnswer(conversation: open, message: item.id, path: url.path)) }
}
