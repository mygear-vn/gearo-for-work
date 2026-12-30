import GearoKit
import SwiftUI

/// Một lần hỏi tải: tải gì, từ đâu, bao nhiêu, giấy phép nào.
struct DownloadRequest: Identifiable {
    let id = UUID()
    let ids: [String]
    let lines: [String]
    let total: Int64

    @MainActor init(engine: EngineOption? = nil, model: CatalogModel? = nil, store: Store) {
        let from = store.t("từ", "from")
        ids = [engine?.id, model?.id].compactMap(\.self)
        lines = [
            engine.map { "llama.cpp \($0.name) \($0.version) (\($0.license)), \($0.size) \(from) \($0.host)" },
            model.map { "\($0.name) \($0.quantization) (\($0.license)), \($0.size) \(from) \($0.host)" },
        ].compactMap(\.self)
        total = (engine?.bytes ?? 0) + (model?.bytes ?? 0)
    }

    /// Chỉ phần tăng tốc của một model đã có.
    @MainActor init(boost m: CatalogModel, store: Store) {
        (ids, total) = ([m.id], m.boostBytes)
        lines = [store.t("Phần tăng tốc", "Speed-up") + " \(m.name) (\(m.license)), \(m.boost ?? "") \(store.t("từ", "from")) \(m.host)"]
    }

    var size: String { total.formatted(.byteCount(style: .file)) }
}

extension View {
    func asksBeforeDownload(_ request: Binding<DownloadRequest?>, store: Store) -> some View {
        alert(
            store.t("Tải \(request.wrappedValue?.size ?? "")?", "Download \(request.wrappedValue?.size ?? "")?"),
            isPresented: Binding { request.wrappedValue != nil } set: { if !$0 { request.wrappedValue = nil } },
            presenting: request.wrappedValue
        ) { r in
            Button(store.t("Tải xuống", "Download")) { r.ids.forEach { store.send(.download($0)) } }
            Button(store.t("Để sau", "Not now"), role: .cancel) {}
        } message: { r in
            Text(r.lines.joined(separator: "\n") + "\n\n"
                + store.t("File được kiểm tra mã SHA-256 trước khi dùng. Chỉ bước tải này cần Internet.\nLưu tại: ",
                    "Files are checked against their SHA-256 before use. Only this download needs the Internet.\nSaved in: ")
                + (store.status?.modelsDir ?? ""))
        }
    }
}

struct TransferRow: View {
    @Environment(Store.self) private var store
    let id: String
    let name: String
    let transfer: Transfer

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(name)
            ProgressView(value: min(max(transfer.fraction, 0), 1)).accessibilityLabel(name)
                .animation(.linear(duration: 0.2), value: transfer.fraction)
            HStack {
                Text(transfer.text).font(.callout).foregroundStyle(.secondary).monospacedDigit()
                Spacer()
                switch transfer.state {
                case .running: Button(store.t("Tạm dừng", "Pause")) { store.send(.pauseDownload(id)) }
                case .verifying: EmptyView()
                case .paused, .failed:
                    Button(store.t("Bỏ bản tải", "Discard")) { store.send(.discardDownload(id)) }
                    Button(store.t("Tiếp tục", "Resume")) { store.send(.download(id)) }
                }
            }
        }
    }
}

/// Bắt đầu cho người mới: một nút cài cả bộ chạy lẫn model hợp với máy.
struct SetupView: View {
    @Environment(Store.self) private var store
    @State private var request: DownloadRequest?

    var body: some View {
        if let s = store.status {
            let engine = store.engine
            let model = s.models.first(where: \.suggested)
            let needsModel = store.models.isEmpty
            let found = needsModel ? s.found.first(where: \.fits) : nil
            VStack(alignment: .leading, spacing: 16) {
                Text(store.t("Cài AI vào máy này", "Set up AI on this Mac")).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
                Text(found == nil
                    ? store.t("Tải một lần, sau đó dùng được khi không có Internet. Nội dung trò chuyện không rời khỏi máy.",
                        "Download once, then use it without the Internet. Your chats do not leave this Mac.")
                    : store.t("Máy đã có model nên không phải tải lại. Nội dung trò chuyện không rời khỏi máy.",
                        "This Mac already has a model, so there is nothing to download again. Your chats do not leave this Mac."))
                Text(s.machine + ". " + store.t("Ổ đĩa còn trống \(s.freeDisk).", "\(s.freeDisk) of disk space free.")).foregroundStyle(.secondary)
                let running = moving(s)
                if engine == nil {
                    Text(store.t("Chưa có bộ chạy AI cho máy này.", "There is no AI engine for this computer yet."))
                } else if !running.isEmpty {
                    ForEach(running, id: \.0) { TransferRow(id: $0.0, name: $0.1, transfer: $0.2) }
                } else if let found {
                    ready(found, s, engine)
                } else if needsModel, model == nil {
                    Text(store.t("Máy không đủ RAM hoặc dung lượng cho các model có sẵn. Hãy giải phóng ổ đĩa rồi mở lại ứng dụng.",
                        "There is not enough memory or disk space for the available models. Free up space and reopen the app."))
                } else {
                    if needsModel, let model {
                        GroupBox {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(store.t("Model hợp với máy: ", "Fits this Mac: ") + model.name).font(.headline)
                                Text(model.note).foregroundStyle(.secondary)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading).padding(8)
                        }
                    }
                    HStack {
                        let r = DownloadRequest(engine: s.engineInstalled ? nil : engine, model: needsModel ? model : nil, store: store)
                        Button(store.t("Tải và cài đặt (\(r.size))", "Download and set up (\(r.size))")) { request = r }
                            .buttonStyle(.borderedProminent).tint(.brand).keyboardShortcut(.defaultAction)
                        Button(store.t("Chọn model khác", "Choose another model")) { store.page = .models }
                    }
                    .controlSize(.large)
                }
            }
            .animation(Motion.page, value: moving(s).count)
            .frame(maxWidth: 560).padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
            .asksBeforeDownload($request, store: store)
        }
    }

    /// Máy đã có model do ứng dụng khác tải: dùng luôn, chỉ tải bộ chạy nếu còn thiếu.
    @ViewBuilder private func ready(_ f: FoundModel, _ s: Status, _ engine: EngineOption?) -> some View {
        GroupBox {
            VStack(alignment: .leading, spacing: 4) {
                Text(store.t("Đã có sẵn trên máy: ", "Already on this Mac: ") + f.name).font(.headline)
                Text(store.t("\(f.size), tải bởi \(f.app). File ở nguyên chỗ cũ.", "\(f.size), downloaded by \(f.app). It stays where it is.")).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(8)
        }
        HStack {
            if s.importing {
                ProgressView().controlSize(.small).accessibilityHidden(true)
                Text(store.t("Đang kiểm tra file…", "Checking the file…"))
            } else {
                Button(store.t("Dùng model này", "Use this model")) { store.send(.useFound(f.path)) }
                    .buttonStyle(.borderedProminent).tint(.brand).keyboardShortcut(.defaultAction)
                Button(store.t("Chọn model khác", "Choose another model")) { store.page = .models }
            }
        }
        .controlSize(.large)
        if !s.engineInstalled, let engine {
            Text(store.t("Sau đó cần tải bộ chạy AI (\(engine.size)).", "After that you need the AI engine (\(engine.size)).")).foregroundStyle(.secondary)
        }
    }

    private func moving(_ s: Status) -> [(String, String, Transfer)] {
        s.engines.compactMap { e in e.transfer.map { (e.id, store.t("Bộ chạy AI", "AI engine"), $0) } }
            + s.models.compactMap { m in m.transfer.map { (m.id, m.name, $0) } }
    }
}

struct ModelsPage: View {
    @Environment(Store.self) private var store
    @State private var request: DownloadRequest?
    @State private var deleting: InstalledModel?
    @State private var importing = false

    var body: some View {
        Form {
            if let s = store.status {
                engine(s)
                if !store.models.isEmpty {
                    Section(store.t("Đã có trên máy", "On this Mac")) { ForEach(store.models) { installed($0, s) } }
                }
                if !s.found.isEmpty {
                    Section {
                        ForEach(s.found) { found($0, s) }
                    } header: {
                        Text(store.t("Tìm thấy trên máy", "Found on this Mac"))
                    } footer: {
                        Text(store.t("Gearo dùng thẳng file này, không sao chép. Xóa model trong ứng dụng kia thì Gearo cũng không dùng được nữa.",
                            "Gearo uses these files in place without copying them. Deleting a model in the other app removes it from Gearo too."))
                    }
                }
                Section {
                    ForEach(s.models.filter { m in !store.models.contains { $0.id == m.id } }) { available($0) }
                } header: {
                    Text(store.t("Có thể tải", "Available to download"))
                } footer: {
                    Text(store.t("Mức hợp máy là ước lượng theo bộ nhớ và chip, không phải số đo.",
                        "How well a model fits is estimated from memory and chip, not measured."))
                }
                Section(store.t("Dùng file có sẵn", "Use your own file")) {
                    LabeledContent {
                        Button(s.importing ? store.t("Đang kiểm tra file…", "Checking the file…") : store.t("Chọn file GGUF…", "Choose a GGUF file…")) { importing = true }
                            .disabled(s.importing)
                    } label: {
                        Text(store.t("File GGUF trên máy", "A GGUF file on this Mac"))
                        Text(store.t("File ở nguyên chỗ cũ. Chỉ thêm file từ nguồn bạn tin.", "It stays where it is. Only add files from sources you trust."))
                    }
                }
            }
        }
        .formStyle(.grouped)
        .animation(Motion.page, value: store.models)
        .onChange(of: store.page == .models, initial: true) { _, here in if here { store.send(.findModels) } }
        .asksBeforeDownload($request, store: store)
        .fileImporter(isPresented: $importing, allowedContentTypes: [.init(filenameExtension: "gguf") ?? .data]) { r in
            if case .success(let url) = r { store.send(.importModel(url.path)) }
        }
        .confirmationDialog(
            deleting.map { store.t("Xóa \($0.name)?", "Remove \($0.name)?") } ?? "",
            isPresented: Binding { deleting != nil } set: { if !$0 { deleting = nil } }, presenting: deleting
        ) { m in
            Button(m.imported ? store.t("Gỡ khỏi danh sách", "Remove from list") : store.t("Xóa model", "Delete model"), role: .destructive) {
                store.send(.deleteModel(m.id))
            }
            Button(store.t("Giữ lại", "Keep"), role: .cancel) {}
        } message: { m in
            Text(m.imported
                ? store.t("File gốc trên máy được giữ nguyên.", "The original file stays on your Mac.")
                : store.t("Xóa file \(m.size) khỏi máy. Muốn dùng lại phải tải lại.", "This deletes a \(m.size) file. You would have to download it again."))
        }
    }

    private func engine(_ s: Status) -> some View {
        Section(store.t("Bộ chạy AI", "AI engine")) {
            LabeledContent {
                if s.engineState == .ready {
                    Button(store.t("Tắt để trả lại RAM", "Stop to free memory")) { store.send(.unload) }
                } else if !s.engineInstalled, let e = store.engine, e.transfer == nil {
                    Button(store.t("Tải bộ chạy (\(e.size))", "Download the engine (\(e.size))")) { request = .init(engine: e, store: store) }
                }
            } label: {
                Text("llama.cpp " + (store.engine?.name ?? ""))
                Text(s.machine)
                Text(s.engineInstalled ? s.engineText : store.t("Chưa cài.", "Not installed."))
            }
            ForEach(s.engines.filter { $0.transfer != nil }) { e in
                if let t = e.transfer { TransferRow(id: e.id, name: "llama.cpp \(e.name)", transfer: t) }
            }
            if s.engines.count > 1 { ForEach(s.engines) { option($0, s) } }
        }
    }

    private func option(_ e: EngineOption, _ s: Status) -> some View {
        LabeledContent {
            if e.installed, !e.current { Button(store.t("Xóa", "Delete")) { store.send(.deleteEngine(e.id)) } }
            Button(e.current ? store.t("Đang chọn", "Selected") : store.t("Chọn", "Select")) { store.send(.selectEngine(e.id)) }
                .disabled(e.current || s.generating != nil)
        } label: {
            Text(e.name)
            Text([e.note, e.installed ? store.t("đã cài", "installed") : e.size,
                e.best ? store.t("hợp với máy này nhất", "best for this Mac") : nil,
                e.failed ? store.t("lần thử trước không chạy được", "did not work last time") : nil,
            ].compactMap(\.self).joined(separator: ", "))
        }
    }

    private func found(_ f: FoundModel, _ s: Status) -> some View {
        LabeledContent {
            Button(s.importing ? store.t("Đang kiểm tra…", "Checking…") : store.t("Dùng", "Use")) { store.send(.useFound(f.path)) }
                .disabled(s.importing || s.generating != nil).accessibilityLabel(store.t("Dùng \(f.name)", "Use \(f.name)"))
        } label: {
            Text(f.name)
            Text("\(f.app), \(f.size)")
            if !f.note.isEmpty { Label(f.note, systemImage: "exclamationmark.triangle").foregroundStyle(.orange) }
        }
        .help(f.path)
    }

    @ViewBuilder private func installed(_ m: InstalledModel, _ s: Status) -> some View {
        let offer = s.models.first { $0.id == m.id }
        let active = store.activeModel?.id == m.id
        LabeledContent {
            Button(active ? store.t("Đang dùng", "In use") : store.t("Dùng", "Use")) { store.send(.selectModel(m.id)) }
                .disabled(active || s.generating != nil).accessibilityLabel(store.t("Dùng \(m.name)", "Use \(m.name)"))
            Button(m.imported ? store.t("Gỡ…", "Remove…") : store.t("Xóa…", "Delete…"), role: .destructive) { deleting = m }
                .disabled(s.generating != nil).accessibilityLabel(store.t("Xóa \(m.name)", "Delete \(m.name)"))
        } label: {
            Text(m.name)
            Text(m.info)
        }
        if let offer, let t = offer.transfer {
            TransferRow(id: m.id, name: store.t("Phần tăng tốc của \(offer.name)", "Speed-up for \(offer.name)"), transfer: t)
        } else if let offer, let size = offer.boost {
            LabeledContent {
                Button(store.t("Tải \(size)…", "Download \(size)…")) { request = .init(boost: offer, store: store) }
                    .accessibilityLabel(store.t("Tải phần tăng tốc cho \(offer.name)", "Download the speed-up for \(offer.name)"))
            } label: {
                Label(store.t("Tăng tốc \(offer.name)", "Speed up \(offer.name)"), systemImage: "bolt")
                Text(store.t("Model phụ đoán trước vài chữ để trả lời nhanh hơn, không đổi chất lượng.",
                    "A small helper model guesses the next words so answers come faster, with the same quality."))
            }
        }
    }

    @ViewBuilder private func available(_ m: CatalogModel) -> some View {
        if let t = m.transfer {
            TransferRow(id: m.id, name: m.name, transfer: t)
        } else {
            LabeledContent {
                Button(store.t("Tải…", "Download…")) { request = .init(model: m, store: store) }
                    .accessibilityLabel(store.t("Tải \(m.name)", "Download \(m.name)"))
            } label: {
                HStack(spacing: 8) {
                    Text("\(m.name) \(m.quantization)")
                    if m.suggested {
                        Text(store.t("Hợp với máy này", "Fits this Mac")).font(.caption).padding(.horizontal, 8).padding(.vertical, 2)
                            .foregroundStyle(.white).background(Color.brand, in: .capsule)
                    }
                }
                Text(m.note)
                Text(store.t("\(m.size), cần khoảng \(m.memory) bộ nhớ, \(m.license)", "\(m.size), needs about \(m.memory) memory, \(m.license)"))
                if m.fit != .good { Label(m.fitNote, systemImage: "exclamationmark.triangle").foregroundStyle(.orange) }
            }
        }
    }
}
