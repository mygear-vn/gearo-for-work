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
            Button(store.t("Tải hoặc quản lý model", "Get or manage models")) { store.page = .models }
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

    private var starters: [String] {
        if store.folder != nil {
            return store.lang == .vi
                ? ["Sắp xếp các file vào thư mục con theo loại.", "Đọc các hóa đơn rồi lập bảng tính Excel gồm số hóa đơn, ngày, số tiền.",
                    "Viết tờ trình Word dựa trên file "]
                : ["Sort the files into subfolders by type.", "Read the invoices and make an Excel sheet with number, date and amount.",
                    "Write a Word memo based on the file "]
        }
        if store.asksDocuments {
            return store.lang == .vi
                ? ["Tài liệu quy định thế nào về ", "Tìm các mốc thời gian và số tiền liên quan tới ", "Tóm tắt nội dung chính về "]
                : ["What do my documents say about ", "Find the dates and amounts related to ", "Summarise the main points about "]
        }
        return store.lang == .vi
            ? ["Viết email xin dời lịch họp sang thứ Năm, giọng lịch sự.", "Tóm tắt đoạn văn sau thành ba ý chính:\n",
                "Lập danh sách việc cần chuẩn bị cho buổi họp khách hàng."]
            : ["Write a polite email asking to move a meeting to Thursday.", "Summarise the following text in three points:\n",
                "List what to prepare for a client meeting."]
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            GearoIcon(pose: .hello, size: 64)
            Text(store.t("Bạn đang cần làm gì?", "What are you working on?")).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
            Text(store.t("Model chạy trên máy này. Nội dung trò chuyện không rời khỏi máy.", "The model runs on this Mac. Your chats do not leave it."))
                .foregroundStyle(.secondary)
            ForEach(starters, id: \.self) { s in
                Button { store.draft = s } label: {
                    Text(s.hasSuffix(" ") ? s + "…" : s.trimmingCharacters(in: .newlines)).frame(maxWidth: .infinity, alignment: .leading)
                }
                .controlSize(.large)
            }
        }
        .frame(maxWidth: 560).padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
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

private struct CopyButton: View {
    @Environment(Store.self) private var store
    let text: () -> String
    @State private var copied = false

    var body: some View {
        Button(store.t("Sao chép", "Copy"), systemImage: copied ? "checkmark" : "doc.on.doc") {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text(), forType: .string)
            copied = true
            announce(store.t("Đã sao chép", "Copied"))
        }
        .contentTransition(.symbolEffect(.replace))
        .task(id: copied) {
            guard copied, (try? await Task.sleep(for: .seconds(1.5))) != nil else { return }
            copied = false
        }
        .help(store.t("Sao chép", "Copy"))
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
        if store.status?.engineState != .ready { return store.t("Đang nạp model vào bộ nhớ…", "Loading the model into memory…") }
        if let p = store.status?.writingPart, p.count == 2 {
            return store.t("Đang ghi ý chính, phần \(p[0]) trong \(p[1])", "Taking notes, part \(p[0]) of \(p[1])")
        }
        if item.steps?.isEmpty == false { return store.t("Đang làm tiếp…", "Working…") }
        return store.thinking ? store.t("Đang suy luận…", "Thinking…") : store.t("Đang đọc câu hỏi…", "Reading your message…")
    }

    private var ended: String? {
        switch item.state {
        case .stopped: store.t("Bạn đã dừng câu trả lời này.", "You stopped this answer.")
        case .truncated: store.t("Câu trả lời bị cắt vì hết ngữ cảnh.", "The answer was cut off: the context is full.")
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
                Text(store.t("Cuộc trò chuyện dài hơn ngữ cảnh, \(store.dropped) tin cũ nhất không được dùng.",
                    "This chat is longer than the context; the \(store.dropped) oldest messages are not used."))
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
                Label(store.t("\(left) thay đổi chưa được làm. Danh sách ở trên là đúng, kể cả khi câu trả lời nói khác.",
                    "\(left) changes were not made. The list above is right, even if the answer says otherwise."), systemImage: "info.circle")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if let sources = item.sources, !live { SourcesView(sources: sources) }
            if let ended { Text(ended).font(.callout).foregroundStyle(.secondary) }
            // Luôn giữ chỗ, để trang không giật khi viết xong.
            HStack(spacing: 2) {
                CopyButton { item.content }
                if !item.content.isEmpty {
                    Button(store.t("Lưu thành Word", "Save as Word"), systemImage: "square.and.arrow.down") { saveAsWord(item, store) }
                        .help(store.t("Lưu thành file Word", "Save as a Word file"))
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
