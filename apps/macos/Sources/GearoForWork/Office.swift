import AppKit
import GearoKit
import SwiftUI
import UniformTypeIdentifiers

/// Hỏi chỗ lưu một file. Tên gợi ý bỏ các ký tự mà Finder không nhận.
@MainActor func askSave(_ name: String, _ type: String) -> String? {
    let panel = NSSavePanel()
    let clean = name.replacing("/", with: "-").replacing(":", with: "-").trimmingCharacters(in: CharacterSet(charactersIn: "….  "))
    panel.nameFieldStringValue = (clean.isEmpty ? "Gearo" : clean) + "." + type
    panel.allowedContentTypes = [UTType(filenameExtension: type) ?? .data]
    return panel.runModal() == .OK ? panel.url?.path : nil
}

@MainActor func copy(_ text: String, _ store: Store) {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
    announce(store.t("Đã sao chép", "Copied"))
}

extension OfficeTool {
    var icon: String {
        switch id {
        case "email": "envelope"
        case "reply": "arrowshape.turn.up.left"
        case "memo": "doc.plaintext"
        case "letter": "building.columns"
        case "notice": "megaphone"
        case "report": "chart.bar.doc.horizontal"
        case "plan": "list.number"
        case "agenda": "person.2"
        case "translate": "character.bubble"
        case "proofread": "checkmark.circle"
        case "rewrite": "pencil.and.outline"
        case "summary": "text.alignleft"
        case "table": "tablecells"
        case "actions": "checklist"
        default: "wand.and.stars"
        }
    }
}

/// Một biểu mẫu đang mở: công cụ có sẵn hoặc mẫu tự viết.
enum OfficeForm: Identifiable {
    case tool(OfficeTool), template(Template)

    var id: String {
        switch self {
        case .tool(let t): t.id
        case .template(let t): "mẫu " + t.id
        }
    }
    var name: String {
        switch self {
        case .tool(let t): t.name
        case .template(let t): t.name
        }
    }
    var about: String {
        switch self {
        case .tool(let t): t.about
        case .template(let t): t.body
        }
    }
    var fields: [ToolField] {
        switch self {
        case .tool(let t): t.fields
        case .template(let t): t.blanks.map { ToolField(id: $0, label: $0, hint: "", kind: .long, options: [], required: true) }
        }
    }
}

struct ToolsPage: View {
    @Environment(Store.self) private var store
    @State private var editing: TemplateDraft?
    @State private var deleting: Template?

    var body: some View {
        @Bindable var store = store
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                if !store.ready {
                    HStack {
                        Text(store.t("Cần cài AI trước khi dùng các công cụ này.", "Set up AI before using these tools."))
                        Button(store.t("Cài đặt AI", "Set up AI")) { store.show(nil) }
                    }
                }
                ForEach(OfficeTool.Group.allCases, id: \.self) { g in
                    section(heading(g)) { ForEach(store.tools.filter { $0.group == g }) { t in tile(t.name, t.about, t.icon) { store.form = t.id } } }
                }
                section(store.t("Mẫu của bạn", "Your templates")) {
                    ForEach(store.templates) { t in
                        tile(t.name, t.body, "doc.on.doc") {
                            if t.blanks.isEmpty { store.start(.runTemplate(id: t.id, values: [:])) } else { store.form = OfficeForm.template(t).id }
                        }
                        .contextMenu {
                            Button(store.t("Sửa mẫu…", "Edit template…")) { editing = .init(id: t.id, name: t.name, body: t.body) }
                            Button(store.t("Xóa mẫu…", "Delete template…"), role: .destructive) { deleting = t }
                        }
                    }
                    tile(store.t("Tạo mẫu mới", "New template"), store.t("Lưu yêu cầu hay dùng, chừa chỗ trống để điền mỗi lần", "Save a request you use often, with blanks to fill in"), "plus") {
                        editing = .init(id: nil, name: "", body: "")
                    }
                }
            }
            .frame(maxWidth: 940, alignment: .leading).padding(24).frame(maxWidth: .infinity)
            .animation(Motion.message, value: store.templates)
        }
        .sheet(item: Binding { opened } set: { store.form = $0?.id }) { FormSheet(form: $0) }
        .sheet(item: $editing) { TemplateSheet(draft: $0) }
        .confirmationDialog(
            deleting.map { store.t("Xóa mẫu \($0.name)?", "Delete the template \($0.name)?") } ?? "",
            isPresented: Binding { deleting != nil } set: { if !$0 { deleting = nil } }, presenting: deleting
        ) { t in
            Button(store.t("Xóa mẫu", "Delete template"), role: .destructive) { store.send(.deleteTemplate(t.id)) }
            Button(store.t("Giữ lại", "Keep"), role: .cancel) {}
        }
    }

    private var opened: OfficeForm? {
        store.tools.first { $0.id == store.form }.map(OfficeForm.tool)
            ?? store.templates.map(OfficeForm.template).first { $0.id == store.form }
    }

    private func heading(_ g: OfficeTool.Group) -> String {
        switch g {
        case .write: store.t("Viết mới", "Write")
        case .edit: store.t("Sửa và dịch", "Edit and translate")
        case .extract: store.t("Rút gọn và lọc ý", "Shorten and extract")
        }
    }

    private func section(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title).font(.title3.bold()).accessibilityAddTraits(.isHeader)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 260), spacing: 10, alignment: .top)], spacing: 10, content: content)
        }
    }

    private func tile(_ name: String, _ about: String, _ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { ToolLabel(name: name, about: about, icon: icon) }.buttonStyle(TileStyle())
    }
}

struct ToolLabel: View {
    let name, about, icon: String

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: icon).font(.title3).foregroundStyle(Color.brandText).frame(width: 26).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(name).fontWeight(.medium)
                Text(about).font(.callout).foregroundStyle(.secondary).lineLimit(2, reservesSpace: true)
            }
            .multilineTextAlignment(.leading)
            Spacer(minLength: 0)
        }
        .padding(12)
    }
}

/// Điền các ô rồi đưa cho model. Chữ đã điền được giữ tới khi thoát, để sửa rồi làm lại.
struct FormSheet: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focus: String?
    let form: OfficeForm

    var body: some View {
        let fields = form.fields
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 4) {
                Text(form.name).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                Text(form.about).foregroundStyle(.secondary).lineLimit(3)
            }
            .padding([.horizontal, .top], 20).padding(.bottom, 12)
            ScrollView {
                VStack(alignment: .leading, spacing: 14) { ForEach(fields, content: field) }
                    .padding(.horizontal, 20).padding(.vertical, 4)
            }
            .fixedSize(horizontal: false, vertical: fields.count < 5)
            HStack {
                if store.busy { Text(store.busyText).font(.callout).foregroundStyle(.secondary) }
                Spacer()
                Button(store.t("Đóng", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(store.t("Bắt đầu", "Start"), action: run).keyboardShortcut(.return, modifiers: .command)
                    .buttonStyle(.borderedProminent).tint(.brand)
                    .disabled(!store.canSend || fields.contains { $0.required && value($0).allSatisfy(\.isWhitespace) })
                    .help(store.t("Bắt đầu (⌘Return)", "Start (⌘Return)"))
            }
            .padding(20)
        }
        .frame(width: 560).frame(maxHeight: 680)
        .onAppear { focus = fields.first { $0.kind != .choice }?.id }
    }

    private func value(_ f: ToolField) -> String { store.filled[form.id]?[f.id] ?? f.options.first ?? "" }

    private func binding(_ f: ToolField) -> Binding<String> {
        Binding { value(f) } set: { store.filled[form.id, default: [:]][f.id] = $0 }
    }

    private func run() {
        let values = Dictionary(uniqueKeysWithValues: form.fields.map { ($0.id, value($0)) })
        switch form {
        case .tool(let t): store.start(.runTool(id: t.id, values: values))
        case .template(let t): store.start(.runTemplate(id: t.id, values: values))
        }
        dismiss()
    }

    private func field(_ f: ToolField) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Text(f.label).fontWeight(.medium)
                if !f.required, f.kind != .choice { Text(store.t("không bắt buộc", "optional")).font(.callout).foregroundStyle(.secondary) }
            }
            .accessibilityHidden(true)
            switch f.kind {
            case .choice:
                Picker(f.label, selection: binding(f)) { ForEach(f.options, id: \.self) { Text($0).tag($0) } }
                    .labelsHidden().fixedSize()
            case .line:
                TextField(f.label, text: binding(f), prompt: Text(f.hint).foregroundStyle(.tertiary)).labelsHidden().textFieldStyle(.roundedBorder).focused($focus, equals: f.id)
            case .long:
                LongField(label: f.label, text: binding(f), hint: f.hint, lines: 4...12).focused($focus, equals: f.id)
            }
        }
    }
}

/// Ô nhiều dòng. Gợi ý tự vẽ, vì `prompt` của ô nhiều dòng có màu như chữ đã gõ.
private struct LongField: View {
    let label: String
    @Binding var text: String
    let hint: String
    let lines: ClosedRange<Int>

    var body: some View {
        TextField("", text: $text, axis: .vertical).labelsHidden().textFieldStyle(.plain).lineLimit(lines)
            .overlay(alignment: .topLeading) {
                if text.isEmpty { Text(hint).foregroundStyle(.secondary).allowsHitTesting(false).accessibilityHidden(true) }
            }
            .padding(8).background(.background, in: .rect(cornerRadius: 7)).overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(.separator) }
            .accessibilityLabel(label).accessibilityHint(hint)
    }
}

struct TemplateDraft: Identifiable {
    let id: String?
    var name, body: String
}

struct TemplateSheet: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State var draft: TemplateDraft

    var body: some View {
        let blank = draft.name.allSatisfy(\.isWhitespace) || draft.body.allSatisfy(\.isWhitespace)
        VStack(alignment: .leading, spacing: 14) {
            Text(draft.id == nil ? store.t("Mẫu mới", "New template") : store.t("Sửa mẫu", "Edit template"))
                .font(.title2.bold()).accessibilityAddTraits(.isHeader)
            TextField(store.t("Tên mẫu", "Template name"), text: $draft.name, prompt: Text(store.t("Tên mẫu, ví dụ: Chào khách mới", "Template name, for example: Welcome a client")))
                .labelsHidden().textFieldStyle(.roundedBorder)
            LongField(label: store.t("Yêu cầu", "Request"), text: $draft.body,
                hint: store.t("Viết lời chào khách mới tên {tên khách}, giới thiệu gói {tên gói}.", "Write a welcome note to {client name} about the {plan} plan."), lines: 7...14)
            Text(store.t("Chỗ nào thay đổi mỗi lần thì đặt trong ngoặc nhọn, như {tên khách}. Khi dùng mẫu, Gearo sẽ hỏi bạn điền.",
                "Put anything that changes in braces, like {client name}. Gearo asks you to fill it in when you use the template."))
                .font(.callout).foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button(store.t("Hủy", "Cancel")) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(store.t("Lưu mẫu", "Save template")) {
                    store.send(.saveTemplate(id: draft.id, name: draft.name, body: draft.body))
                    dismiss()
                }
                .keyboardShortcut(.return, modifiers: .command).buttonStyle(.borderedProminent).tint(.brand).disabled(blank)
            }
        }
        .padding(20).frame(width: 520)
    }
}

/// Việc cần làm của không gian đang mở. Người trong nhóm cũng thấy nếu không gian được chia sẻ.
struct TasksPage: View {
    @Environment(Store.self) private var store
    @State private var title = ""
    @State private var assignee = ""
    @State private var due = ""
    @FocusState private var typing: Bool

    var body: some View {
        let open = store.tasks.filter { !$0.done }
        let done = store.tasks.filter(\.done)
        Form {
            Section {
                HStack(spacing: 8) {
                    TextField(store.t("Việc", "Task"), text: $title, prompt: Text(store.t("Thêm việc cần làm", "Add a task"))).focused($typing)
                    TextField(store.t("Người phụ trách", "Owner"), text: $assignee, prompt: Text(store.t("Ai làm", "Who"))).frame(width: 130)
                    TextField(store.t("Hạn", "Due"), text: $due, prompt: Text(store.t("Hạn", "Due"))).frame(width: 110)
                    Button(store.t("Thêm", "Add"), action: add).disabled(title.allSatisfy(\.isWhitespace))
                }
                .labelsHidden().textFieldStyle(.roundedBorder).onSubmit(add)
            } footer: {
                if store.tasks.isEmpty {
                    Text(store.t("Gearo cũng rút được việc từ biên bản họp hay email: mở Công cụ, chọn Rút việc cần làm, rồi bấm Đưa vào việc cần làm dưới câu trả lời.",
                        "Gearo can also pull tasks from minutes or email: open Tools, choose Find action items, then press Add to tasks under the answer."))
                }
            }
            if !open.isEmpty { Section(store.t("Đang làm", "To do")) { ForEach(open, content: row) } }
            if !done.isEmpty { Section(store.t("Đã xong", "Done")) { ForEach(done, content: row) } }
        }
        .formStyle(.grouped)
        .animation(Motion.message, value: store.tasks)
    }

    private func add() {
        guard !title.allSatisfy(\.isWhitespace) else { return }
        store.send(.addTask(title: title, assignee: assignee, due: due))
        (title, due) = ("", "")
        typing = true
    }

    private func row(_ t: TaskItem) -> some View {
        let facts = [t.assignee, t.due, t.author.isEmpty ? "" : store.t("\(t.author) thêm", "added by \(t.author)")].filter { !$0.isEmpty }
        return HStack {
            Toggle(isOn: Binding { t.done } set: { store.send(.setTaskDone(id: t.id, done: $0)) }) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(t.title).foregroundStyle(t.done ? .secondary : .primary).textSelection(.enabled)
                    if !facts.isEmpty { Text(facts.joined(separator: " · ")).font(.callout).foregroundStyle(.secondary) }
                }
            }
            .toggleStyle(.checkbox)
            Spacer()
            Button(store.t("Xóa \(t.title)", "Delete \(t.title)"), systemImage: "trash") { store.send(.deleteTask(t.id)) }
                .labelStyle(.iconOnly).buttonStyle(.borderless).help(store.t("Xóa việc này", "Delete this task"))
        }
    }
}

struct SaveTasksButton: View {
    @Environment(Store.self) private var store

    var body: some View {
        Button(store.t("Lưu thành Excel…", "Save as Excel…"), systemImage: "square.and.arrow.down") {
            let name = store.t("Việc cần làm", "Tasks") + " " + (store.workspace?.name ?? "")
            if let path = askSave(name, "xlsx") { store.send(.saveTasks(path)) }
        }
        .disabled(store.tasks.isEmpty)
    }
}

/// Các chỗ khác nhau giữa hai bản, do máy so từng câu, không qua model.
struct ComparisonSheet: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    let comparison: Comparison

    var body: some View {
        let c = comparison
        VStack(alignment: .leading, spacing: 12) {
            Text(c.differences.isEmpty ? store.t("Hai bản giống nhau", "The two versions match")
                : store.t("\(c.differences.count) chỗ khác nhau", "\(c.differences.count) differences"))
                .font(.title2.bold()).accessibilityAddTraits(.isHeader)
            Text(store.t("Bản cũ: \(c.oldName)\nBản mới: \(c.newName)\n\(c.same) câu giữ nguyên.", "Old: \(c.oldName)\nNew: \(c.newName)\n\(c.same) sentences unchanged."))
                .foregroundStyle(.secondary).lineLimit(5).textSelection(.enabled)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    ForEach(Array(c.differences.enumerated()), id: \.offset) { i, d in
                        VStack(alignment: .leading, spacing: 6) {
                            if let old = d.old { side(d.new == nil ? store.t("Đã bỏ", "Removed") : store.t("Cũ", "Old"), old, .red, strike: true) }
                            if let new = d.new { side(d.old == nil ? store.t("Thêm mới", "Added") : store.t("Mới", "New"), new, .green, strike: false) }
                        }
                        .padding(12).frame(maxWidth: .infinity, alignment: .leading).background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 8))
                    }
                }
            }
            HStack {
                Button(store.t("Nhờ AI giải thích", "Explain with AI")) { store.start(.explainComparison(old: c.old, new: c.new)) }
                    .disabled(!store.canSend || c.differences.isEmpty)
                Button(store.t("Lưu thành Word…", "Save as Word…")) {
                    if let path = askSave(store.t("So sánh ", "Comparison ") + (c.newName as NSString).deletingPathExtension, "docx") {
                        store.send(.saveComparison(old: c.old, new: c.new, path: path))
                    }
                }
                Spacer()
                Button(store.t("Đóng", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(20).frame(width: 700, height: 600)
    }

    private func side(_ label: String, _ pieces: [Comparison.Piece], _ color: Color, strike: Bool) -> some View {
        var text = AttributedString()
        for p in pieces {
            var s = AttributedString(p.text)
            // Có gạch hoặc in đậm để không chỉ phân biệt bằng màu.
            if p.changed {
                s.backgroundColor = color.opacity(0.25)
                if strike { s.strikethroughStyle = .single } else { s.inlinePresentationIntent = .stronglyEmphasized }
            }
            text += s
        }
        return HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(label).font(.callout).foregroundStyle(.secondary).frame(width: 66, alignment: .leading)
            Text(text).textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }
}
