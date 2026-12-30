import Foundation
import Observation

public enum Page: CaseIterable, Sendable { case chat, tools, documents, tasks, team, models, settings }

/// Một tin nhắn trên màn hình. Là class để chữ mới chỉ làm vẽ lại đúng tin đó.
@MainActor @Observable
public final class MessageItem: Identifiable {
    public nonisolated let id: Int64
    public nonisolated let role: Message.Role
    public private(set) var content: String
    public private(set) var state: Message.State
    public private(set) var model: String?
    public private(set) var facts: String?
    public private(set) var sources: [Source]?
    public private(set) var steps: [Step]?
    public private(set) var tool = false
    public private(set) var hasTable = false
    public private(set) var hasTasks = false
    @ObservationIgnored private var parsed: MarkdownStream?
    public private(set) var version = 0

    init(_ m: Message) {
        (id, role, content, state) = (m.id, m.role, m.content, m.state)
        update(m)
    }

    /// Câu trả lời đã đổi file thì phải hoàn tác trước khi bỏ nó.
    public var changedFiles: Bool { steps?.contains { $0.kind != .read && $0.state == .done } == true }
    public var asksPermission: Bool { steps?.contains { $0.state == .waiting } == true }

    /// Tin chưa hiện ra thì chưa tốn công phân tích.
    public var text: MarkdownStream {
        _ = version
        if parsed == nil { parsed = MarkdownStream(content) }
        return parsed ?? MarkdownStream()
    }

    func append(_ text: String) {
        content += text
        parsed?.append(text)
        version += 1
    }

    func update(_ m: Message) {
        if content != m.content {
            content = m.content
            parsed = nil
            version += 1
        }
        if state != m.state { state = m.state }
        model = m.model
        if sources != m.sources { sources = m.sources }
        if steps != m.steps { steps = m.steps }
        (tool, hasTable, hasTasks) = (m.tool == true, m.hasTable == true, m.hasTasks == true)
        if let n = m.tokens, let speed = m.tokensPerSec, n > 0 { facts = "\(n) token · \(Int(speed.rounded())) token/s" }
    }
}

@MainActor @Observable
public final class Store {
    public var page: Page = .chat
    public private(set) var settings: Settings?
    public private(set) var status: Status?
    public private(set) var conversations: [Conversation] = []
    public private(set) var models: [InstalledModel] = []
    public private(set) var workspaces: [Workspace] = []
    public private(set) var documents: [Document] = []
    public private(set) var tasks: [TaskItem] = []
    public private(set) var templates: [Template] = []
    public private(set) var members: [Member] = []
    public var comparison: Comparison?
    public var invite: Invite?
    /// Lọc danh sách cuộc trò chuyện ở thanh bên.
    public var filter = ""
    public private(set) var loaded = false
    public private(set) var open: String?
    public private(set) var messages: [MessageItem] = []
    public private(set) var thinking = false
    public private(set) var dropped = 0
    public private(set) var sending = false
    public var error: String?
    public private(set) var fatal: String?
    /// Lõi dừng ngoài ý muốn; bấm khởi động lại là dùng tiếp được.
    public private(set) var lost = false
    /// Chữ của tài liệu đang xem.
    public var viewing: DocumentText?
    public private(set) var audit: [AuditEntry] = []

    /// Công cụ đang mở biểu mẫu, và chữ đã điền trong từng biểu mẫu.
    public var form: String?
    public var filled: [String: [String: String]] = [:]

    public var draft = ""
    public private(set) var editing: Int64?

    @ObservationIgnored private var transmit: (Command) -> Void = { _ in }
    @ObservationIgnored private var closing = false

    public init() {}

    public func connect(_ core: Core) {
        transmit = core.send
        (lost, fatal, closing) = (false, nil, false)
        Task { [weak self] in
            for await event in core.events {
                self?.apply(event)
                core.handled()
            }
        }
    }

    /// Dùng trong test: xem lệnh được gửi đi mà không cần lõi.
    func connect(_ transmit: @escaping (Command) -> Void) { self.transmit = transmit }

    public func willClose() { closing = true }

    public func apply(_ event: Event) {
        switch event {
        case .hello(let version):
            if version != 2 {
                fatal = t("Bộ xử lý và giao diện khác phiên bản. Hãy cài lại ứng dụng.",
                    "The app and its core are different versions. Reinstall the app.")
            }
        case .settings(let s, let st):
            settings = s
            if let st { status = st }
        case .status(let s):
            if s.generating == nil { (thinking, dropped) = (false, 0) }
            status = s
        case .library(let l):
            // Chỉ gán phần đổi để không vẽ lại cả cửa sổ.
            if workspaces != l.workspaces { workspaces = l.workspaces }
            if documents != l.documents { documents = l.documents }
            if conversations != l.conversations { conversations = l.conversations }
            if models != l.models { models = l.models }
            if tasks != l.tasks ?? [] { tasks = l.tasks ?? [] }
            if templates != l.templates ?? [] { templates = l.templates ?? [] }
            if members != l.members ?? [] { members = l.members ?? [] }
            loaded = true
        case .conversation(let id, let list):
            if open != id { editing = nil }
            (open, sending) = (id, false)
            merge(list)
        case .text(let id, let append, let thinking, let dropped):
            if self.thinking != thinking { self.thinking = thinking }
            if self.dropped != dropped { self.dropped = dropped }
            if !append.isEmpty { messages.last { $0.id == id }?.append(append) }
        case .sendRejected(let text, let e):
            (sending, error) = (false, e)
            if draft.isEmpty { draft = text }
        case .document(let d): viewing = d
        case .comparison(let c): comparison = c
        case .invite(let i): invite = i
        case .failed(let e): (sending, error) = (false, e)
        case .fatal(let e): fatal = e
        case .audit(let log): audit = log
        case .lost:
            if !closing, fatal == nil { (lost, sending, status) = (true, false, nil) }
        }
    }

    /// Giữ nguyên các tin đã có để không vẽ lại và không mất vị trí cuộn.
    private func merge(_ list: [Message]) {
        let old = Dictionary(messages.map { ($0.id, $0) }) { a, _ in a }
        let next = list.map { m in
            guard let item = old[m.id] else { return MessageItem(m) }
            item.update(m)
            return item
        }
        if next.map(\.id) != messages.map(\.id) { messages = next }
    }

    // MARK: Suy ra

    public var lang: Lang { settings?.lang ?? .vi }
    public func t(_ vi: String, _ en: String) -> String { lang == .vi ? vi : en }
    public var activeModel: InstalledModel? { models.first { $0.id == settings?.activeModel } }
    public var ready: Bool { status?.engineInstalled == true && activeModel != nil }
    /// Cuộc trò chuyện đang mở có đang được trả lời không.
    public var writing: Bool { open != nil && status?.generating == open }
    public var busyElsewhere: Bool { status?.generating != nil && !writing }
    public var busy: Bool { sending || status?.generating != nil }
    public var busyText: String { t("Gearo đang viết câu trả lời khác.", "Gearo is writing another answer.") }
    public var canSend: Bool { ready && !sending && !lost && status?.generating == nil }
    public var title: String {
        conversations.first { $0.id == open }?.title ?? t("Cuộc trò chuyện mới", "New chat")
    }
    public var workspace: Workspace? { workspaces.first { $0.id == settings?.workspace } }
    /// Câu hỏi sắp gửi có được tìm trong tài liệu không.
    public var asksDocuments: Bool { settings?.useDocuments == true && !documents.isEmpty && folder == nil && !usesTool }
    /// Cuộc trò chuyện bắt đầu từ một công cụ thì không tìm trong tài liệu.
    public var usesTool: Bool { messages.contains(where: \.tool) }
    public var tools: [OfficeTool] { settings?.tools ?? [] }
    /// Thư mục đã giao trong không gian đang mở.
    public var folder: String? { workspace?.folder }
    /// Khớp không phân biệt hoa thường và dấu, để gõ "hop dong" vẫn ra "Hợp đồng".
    public var filtered: [Conversation] {
        let f = filter.trimmingCharacters(in: .whitespaces).replacing("đ", with: "d").replacing("Đ", with: "D")
        if f.isEmpty { return conversations }
        return conversations.filter {
            $0.title.replacing("đ", with: "d").replacing("Đ", with: "D").range(of: f, options: [.caseInsensitive, .diacriticInsensitive]) != nil
        }
    }
    public var engine: EngineOption? { status?.engines.first(where: \.current) }

    // MARK: Hành động

    public func send(_ command: Command) { transmit(command) }

    public func show(_ conversation: String?) {
        page = .chat
        editing = nil
        if conversation != open || conversation == nil { send(.openConversation(conversation)) }
    }

    public func select(workspace id: String) {
        guard id != settings?.workspace else { return }
        (editing, filter) = (nil, "")
        send(.selectWorkspace(id))
    }

    public func submit() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard canSend, !text.isEmpty else { return }
        if let id = editing, let open {
            send(.editAndResend(conversation: open, message: id, text: text))
        } else {
            send(.send(conversation: open, text: text))
        }
        (sending, draft, editing, error) = (true, "", nil, nil)
    }

    /// Biên bản hoặc bản tóm tắt, mở trong một cuộc trò chuyện mới.
    public func digest(_ d: Document) {
        start(.writeMinutes(d.id))
    }

    /// Các lệnh mở một cuộc trò chuyện mới có câu trả lời.
    public func start(_ command: Command) {
        guard canSend else { return }
        (page, editing, error, sending, comparison) = (.chat, nil, nil, true, nil)
        send(command)
    }

    public func startEdit(_ m: MessageItem) { (editing, draft) = (m.id, m.content) }
    public func cancelEdit() { (editing, draft) = (nil, "") }
}
