import GearoKit
import SwiftUI

struct ChatPage: View {
    @Environment(Store.self) private var store

    var body: some View {
        Group {
            if !store.loaded {
                Color.clear
            } else if !store.ready, store.messages.isEmpty {
                SetupView()
            } else {
                VStack(spacing: 0) {
                    // Cái cũ đi ngay, cái mới hiện dần.
                    if store.messages.isEmpty {
                        Welcome().modifier(FadeWhenBuilt())
                    } else {
                        Transcript().modifier(FadeWhenBuilt()).id(store.open)
                    }
                    Composer()
                }
            }
        }
    }
}

struct ModelMenu: View {
    @Environment(Store.self) private var store

    var body: some View {
        Menu {
            Picker("Model", selection: Binding { store.settings?.activeModel } set: { if let id = $0 { store.send(.selectModel(id)) } }) {
                ForEach(store.models) { Text($0.name).tag(Optional($0.id)) }
            }
            .pickerStyle(.inline).disabled(store.status?.generating != nil)
            Divider()
            Button(store.t("Thêm hoặc đổi model", "Add or change models")) { store.page = .models }
        } label: {
            // Thanh công cụ mặc định chỉ giữ biểu tượng, nên phải yêu cầu giữ cả tên model.
            Label(store.activeModel?.name ?? store.t("Chọn model", "Choose a model"), systemImage: "cpu")
        }
        .labelStyle(.titleAndIcon)
        .accessibilityLabel(store.t("Model đang dùng", "Active model"))
        .accessibilityValue(store.activeModel?.name ?? "")
    }
}

private struct Welcome: View {
    @Environment(Store.self) private var store

    /// Gợi ý chỉ hiện khi có tài liệu hoặc thư mục; còn lại là các công cụ.
    private var starters: [String] {
        if store.folder != nil {
            return store.lang == .vi
                ? ["Sắp xếp các file vào thư mục con theo loại.", "Đọc các hóa đơn rồi lập bảng tính Excel gồm số hóa đơn, ngày, số tiền.",
                    "Viết tờ trình Word dựa trên file "]
                : ["Sort the files into subfolders by type.", "Read the invoices and make an Excel sheet with number, date and amount.",
                    "Write a Word memo based on the file "]
        }
        guard store.asksDocuments else { return [] }
        return store.lang == .vi
            ? ["Tài liệu quy định thế nào về ", "Tìm các mốc thời gian và số tiền liên quan tới "]
            : ["What do my documents say about ", "Find the dates and amounts related to "]
    }

    var body: some View {
        let quick = ["email", "summary", "proofread", "translate", "actions", "report"].compactMap { id in store.tools.first { $0.id == id } }
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 14) {
                    GearoIcon(pose: .hello, size: 64)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(store.t("Hôm nay bạn cần làm gì?", "What do you need done?")).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
                        Text(store.t("Gõ câu hỏi ở dưới, hoặc chọn một việc để bắt đầu.", "Type a question below, or pick a task to start.")).foregroundStyle(.secondary)
                    }
                }
                .padding(.bottom, 6)
                ForEach(starters, id: \.self) { s in
                    Button { store.draft = s } label: {
                        Text(s.hasSuffix(" ") ? s + "…" : s).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .controlSize(.large)
                }
                if store.folder == nil {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 260), spacing: 10, alignment: .top)], spacing: 10) {
                        ForEach(quick) { t in
                            Button { (store.form, store.page) = (t.id, .tools) } label: { ToolLabel(name: t.name, about: t.about, icon: t.icon) }.buttonStyle(TileStyle())
                        }
                    }
                    Button(store.t("Xem tất cả công cụ", "See all tools")) { store.page = .tools }.buttonStyle(.link)
                }
            }
            .frame(maxWidth: 660).padding(24).frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.center, for: .alignment).scrollBounceBehavior(.basedOnSize)
    }
}

private struct Transcript: View {
    @Environment(Store.self) private var store
    /// Đang ở cuối thì đi theo chữ mới; người dùng cuộn lên đọc thì đứng yên.
    @State private var atEnd = true
    @State private var position = ScrollPosition(edge: .bottom)

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 24) {
                ForEach(store.messages) { m in
                    Group { if m.role == .user { Question(item: m) } else { Answer(item: m, last: m.id == store.messages.last?.id) } }
                        .transition(.rise)
                }
            }
            .frame(maxWidth: 760).padding(.horizontal, 24).padding(.vertical, 20).frame(maxWidth: .infinity)
            .animation(Motion.message, value: store.messages.count)
        }
        .scrollPosition($position)
        .defaultScrollAnchor(.bottom, for: .initialOffset)
        .defaultScrollAnchor(atEnd ? .bottom : nil, for: .sizeChanges)
        .onScrollGeometryChange(for: Place.self) { g in
            Place(top: g.visibleRect.minY, below: g.contentSize.height - g.visibleRect.maxY, height: g.contentSize.height)
        } action: { old, new in
            // Chữ mới làm trang dài ra hay danh sách ước lượng lại chiều cao không phải là người dùng cuộn; chỉ ngừng đi theo khi vị trí lùi lên.
            if new.below <= 40 { if !atEnd { atEnd = true } } else if new.top < old.top - 1, new.height == old.height, atEnd { atEnd = false }
        }
        .onChange(of: store.messages.count) { withAnimation(Motion.message) { position.scrollTo(edge: .bottom) } }
        .overlay(alignment: .bottom) {
            if !atEnd {
                Button(store.t("Xuống cuối", "Go to the end"), systemImage: "arrow.down") {
                    withAnimation(Motion.message) { position.scrollTo(edge: .bottom) }
                }
                .labelStyle(.iconOnly).buttonBorderShape(.circle).controlSize(.large).padding(10).transition(.opacity)
            }
        }
        .animation(Motion.control, value: atEnd)
    }
}

private struct Place: Equatable {
    var top, below, height: CGFloat
}

struct CopyButton: View {
    @Environment(Store.self) private var store
    var title: String?
    let text: () -> String
    @State private var copied = false

    var body: some View {
        Button(title ?? store.t("Sao chép", "Copy"), systemImage: copied ? "checkmark" : "doc.on.doc") {
            copy(text(), store)
            copied = true
        }
        .contentTransition(.symbolEffect(.replace))
        .task(id: copied) {
            guard copied, (try? await Task.sleep(for: .seconds(1.5))) != nil else { return }
            copied = false
        }
        .help(title ?? store.t("Sao chép", "Copy"))
    }
}

private struct Question: View {
    @Environment(Store.self) private var store
    @Environment(\.textScale) private var scale
    let item: MessageItem

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            Text(item.content).font(.system(size: 14 * scale)).lineSpacing(3 * scale).textSelection(.enabled)
                .padding(.horizontal, 14).padding(.vertical, 10)
                .background(.quaternary, in: .rect(cornerRadius: 16))
                .frame(maxWidth: 600, alignment: .trailing)
            HStack(spacing: 2) {
                CopyButton { item.content }
                Button(store.t("Sửa và gửi lại", "Edit and resend"), systemImage: "pencil") { store.startEdit(item) }
                    .disabled(!store.canSend).help(store.t("Sửa và gửi lại", "Edit and resend"))
            }
            .messageActions()
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .accessibilityElement(children: .contain).accessibilityLabel(store.t("Bạn", "You"))
    }
}

private struct Answer: View {
    @Environment(Store.self) private var store
    let item: MessageItem
    let last: Bool

    private var live: Bool { item.state == .streaming }

    private var waiting: String? {
        guard live, !item.asksPermission, item.content.isEmpty || item.steps != nil else { return nil }
        if item.steps?.contains(where: { $0.state == .running }) == true { return store.t("Đang đọc file…", "Reading a file…") }
        if let name = store.status?.serving { return store.t("Đang trả lời \(name) trong nhóm, xong sẽ tới bạn.", "Answering \(name) from your team first. You are next.") }
        if store.status?.engineState != .ready { return store.t("Đang mở model, lần đầu hơi lâu…", "Opening the model. The first time takes a little longer…") }
        if let p = store.status?.writingPart, p.count == 2 {
            return store.t("Đang ghi ý chính, phần \(p[0]) trong \(p[1])", "Taking notes, part \(p[0]) of \(p[1])")
        }
        if item.steps?.isEmpty == false { return store.t("Đang làm tiếp…", "Working…") }
        return store.thinking ? store.t("Đang suy luận…", "Thinking…") : store.t("Đang đọc câu hỏi…", "Reading your message…")
    }

    private var ended: String? {
        switch item.state {
        case .stopped: store.t("Bạn đã bấm dừng ở đây.", "You stopped it here.")
        case .truncated: store.t("Câu trả lời dừng giữa chừng vì cuộc trò chuyện đã quá dài. Mở cuộc mới, hoặc tăng trí nhớ trong Cài đặt.", "The answer stopped early because this chat is too long. Start a new one, or raise the memory in Settings.")
        case .interrupted: store.t("Câu trả lời bị gián đoạn.", "The answer was interrupted.")
        case .done, .streaming: nil
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                if live, waiting == nil { GearoIcon(pose: .speaking, size: 24) }
                Text(item.model ?? "Gearo").font(.callout).foregroundStyle(.secondary)
            }
            .frame(minHeight: 24, alignment: .leading)
            if live, store.dropped > 0 {
                Text(store.t("Cuộc trò chuyện đã dài nên \(store.dropped) tin cũ nhất không được đọc lại.",
                    "This chat is long, so the \(store.dropped) oldest messages were not reread."))
                    .font(.callout).foregroundStyle(.secondary)
            }
            if let steps = item.steps, !steps.isEmpty { StepsView(item: item, steps: steps) }
            if let waiting {
                HStack(spacing: 8) {
                    GearoIcon(pose: store.thinking ? .thinking : .reading, size: 32)
                    Text(waiting).foregroundStyle(.secondary).contentTransition(.opacity)
                }
                .transition(.rise)
                .onChange(of: waiting, initial: true) { announce(waiting) }
            }
            MarkdownView(text: item.text)
            if !live, let left = item.steps?.filter({ [.refused, .failed, .cancelled].contains($0.state) && $0.kind != .read }).count, left > 0 {
                // Model đôi khi kể là đã làm cả việc bị từ chối.
                Label(store.t("Có \(left) thay đổi chưa làm. Nếu câu trả lời nói khác thì hãy tin danh sách ở trên.",
                    "\(left) changes were not made. If the answer says otherwise, trust the list above."), systemImage: "info.circle")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if let sources = item.sources, !live { SourcesView(sources: sources) }
            if let ended { Text(ended).font(.callout).foregroundStyle(.secondary) }
            if item.hasTasks, !live, let open = store.open {
                Button(store.t("Đưa vào việc cần làm", "Add to tasks"), systemImage: "checklist") {
                    store.send(.takeTasks(conversation: open, message: item.id))
                    store.page = .tasks
                }
            }
            // Luôn giữ chỗ, để trang không giật khi viết xong.
            HStack(spacing: 2) {
                CopyButton { item.content }
                if !item.content.isEmpty {
                    Button(store.t("Lưu thành Word", "Save as Word"), systemImage: "square.and.arrow.down") { saveAnswer(item, store) }
                        .help(store.t("Lưu thành file Word", "Save as a Word file"))
                    if item.hasTable {
                        Button(store.t("Lưu bảng thành Excel", "Save the table as Excel"), systemImage: "tablecells") { saveAnswer(item, store, "xlsx") }
                            .help(store.t("Lưu bảng thành Excel", "Save the table as Excel"))
                    }
                }
                if last, store.canSend, !item.changedFiles, let open = store.open {
                    Button(store.t("Trả lời lại", "Answer again"), systemImage: "arrow.clockwise") { store.send(.regenerate(open)) }
                        .help(store.t("Trả lời lại", "Answer again"))
                }
                if let facts = item.facts { Text(facts).font(.caption).foregroundStyle(.secondary).monospacedDigit().padding(.leading, 6) }
            }
            .messageActions().opacity(live ? 0 : 1).disabled(live).accessibilityHidden(live)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(Motion.control, value: live).animation(Motion.control, value: waiting)
        .accessibilityElement(children: .contain).accessibilityLabel(store.t("Câu trả lời", "Answer"))
        .onChange(of: live) { if !live { announce(store.t("Đã trả lời xong", "Answer finished")) } }
    }
}

extension View {
    fileprivate func messageActions() -> some View {
        labelStyle(.iconOnly).buttonStyle(.borderless).foregroundStyle(.secondary)
    }
}
