import GearoKit
import SwiftUI

/// Cho đồng nghiệp hỏi Gearo trên máy này bằng trình duyệt. Luôn tắt khi mở ứng dụng.
struct TeamPage: View {
    @Environment(Store.self) private var store
    @State private var route: Route = .tailscale
    @State private var name = ""
    @State private var deleting: Member?
    @State private var asking = false

    var body: some View {
        if let s = store.settings, let team = store.status?.team {
            Form {
                connection(team, locked: s.offlineLock)
                sharing
                people
            }
            .formStyle(.grouped)
            .animation(Motion.page, value: team).animation(Motion.message, value: store.members)
            .onAppear { store.send(.findLinks) }
            .onChange(of: team.available, initial: true) { _, found in
                if !found.contains(route), route != .local, let first = found.first { route = first }
            }
            .sheet(item: Binding { store.invite } set: { store.invite = $0 }) { InviteSheet(invite: $0) }
            .confirmationDialog(
                deleting.map { store.t("Xóa \($0.name) khỏi nhóm?", "Remove \($0.name) from the team?") } ?? "",
                isPresented: Binding { deleting != nil } set: { if !$0 { deleting = nil } }, presenting: deleting
            ) { m in
                Button(store.t("Xóa khỏi nhóm", "Remove"), role: .destructive) { store.send(.deleteMember(m.id)) }
                Button(store.t("Giữ lại", "Keep"), role: .cancel) {}
            } message: { _ in
                Text(store.t("Mã vào của người này hết tác dụng ngay và các cuộc trò chuyện của họ bị xóa. Không khôi phục được.",
                    "Their code stops working at once and their chats are deleted. This cannot be undone."))
            }
            .confirmationDialog(store.t("Mở địa chỉ công khai qua Cloudflare?", "Open a public address through Cloudflare?"), isPresented: $asking) {
                Button(store.t("Mở cho nhóm", "Open to the team")) { store.send(.openTeam(.cloudflare)) }
                Button(store.t("Để sau", "Not now"), role: .cancel) {}
            } message: {
                Text(store.t("Ai có địa chỉ cũng mở được trang nhập mã, nhưng phải có mã mới vào được. Nội dung đi qua máy chủ của Cloudflare. Bạn cũng đồng ý với điều khoản của Cloudflare khi dùng.",
                    "Anyone with the address can open the sign-in page, but only a code lets them in. Traffic passes through Cloudflare’s servers, and using it means you accept Cloudflare’s terms."))
            }
        }
    }

    @ViewBuilder private func connection(_ team: Team, locked: Bool) -> some View {
        Section {
            switch team.state {
            case .ready:
                LabeledContent {
                    Button(store.t("Đóng", "Close")) { store.send(.openTeam(nil)) }
                } label: {
                    Label(store.t("Nhóm đang mở", "The team is open"), systemImage: "circle.fill").foregroundStyle(.primary, .green)
                    Text(reach(team.route ?? .local))
                }
                if let url = team.url {
                    LabeledContent {
                        CopyButton { url }.labelStyle(.iconOnly).buttonStyle(.borderless)
                    } label: {
                        Text(url).textSelection(.enabled).monospaced()
                    }
                }
            case .starting:
                LabeledContent {
                    Button(store.t("Hủy", "Cancel")) { store.send(.openTeam(nil)) }
                } label: {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small).accessibilityHidden(true)
                        Text(team.route == .cloudflare
                            ? store.t("Đang xin địa chỉ từ Cloudflare và gọi thử. Có thể mất tới hai phút.", "Getting an address from Cloudflare and testing it. This can take two minutes.")
                            : store.t("Đang mở…", "Opening…"))
                    }
                }
            case .off, .failed:
                if let e = team.error { Label(e, systemImage: "exclamationmark.triangle").textSelection(.enabled) }
                Picker(store.t("Đồng nghiệp vào bằng", "Colleagues connect through"), selection: $route) {
                    ForEach(Route.allCases, id: \.self) { Text(label($0)).tag($0) }
                }
                .pickerStyle(.radioGroup)
                LabeledContent {
                    Button(store.t("Mở cho nhóm", "Open to the team")) { route == .cloudflare ? asking = true : store.send(.openTeam(route)) }
                        .buttonStyle(.borderedProminent).tint(.brand).disabled(missing(team) || (locked && route != .local))
                } label: {
                    Text(locked && route != .local
                        ? store.t("Khóa ngoại tuyến đang bật. Tắt trong Cài đặt nếu muốn mở cho nhóm.", "The offline lock is on. Turn it off in Settings to open the team.")
                        : missing(team) ? install : reach(route)).foregroundStyle(.secondary)
                }
                if missing(team) {
                    HStack {
                        Link(store.t("Xem cách cài", "How to install"), destination: URL(string: route == .tailscale
                            ? "https://tailscale.com/download/mac" : "https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/downloads/")!)
                        Button(store.t("Kiểm tra lại", "Check again")) { store.send(.findLinks) }
                    }
                }
            }
        } header: {
            Text(store.t("Kết nối", "Connection"))
        } footer: {
            Text(store.t("Đồng nghiệp hỏi Gearo bằng trình duyệt, còn model và tài liệu vẫn nằm trên máy này. Máy phải bật và Gearo phải mở. Thoát ứng dụng là nhóm đóng lại.",
                "Colleagues use Gearo in a browser while the model and documents stay on this Mac. The Mac has to be on with Gearo open; quitting the app closes the team."))
        }
    }

    private var sharing: some View {
        Section {
            ForEach(store.workspaces) { w in
                Toggle(isOn: Binding { w.shared == true } set: { store.send(.shareWorkspace(id: w.id, on: $0)) }) { Text(w.name) }
            }
        } header: {
            Text(store.t("Không gian nhóm được dùng", "Workspaces the team can use"))
        } footer: {
            Text(store.t("Trong không gian được chọn, cả nhóm hỏi được mọi tài liệu và thấy chung danh sách việc cần làm. Trên trang web, mỗi người chỉ thấy cuộc trò chuyện của mình. Toàn bộ dữ liệu nằm trên máy này. Thư mục bạn giao cho trợ lý không được chia sẻ.",
                "In a selected workspace the team can ask about every document and shares one task list. On the web page people see only their own chats. All of the data is stored on this Mac. A folder you give the assistant is never shared."))
        }
    }

    private var people: some View {
        Section {
            ForEach(store.members) { m in
                LabeledContent {
                    Button(store.t("Cấp mã mới", "New code")) { store.send(.renewCode(m.id)) }
                        .help(store.t("Mã cũ hết tác dụng ngay.", "The old code stops working at once.")).accessibilityLabel(store.t("Cấp mã mới cho \(m.name)", "New code for \(m.name)"))
                    Button(store.t("Xóa…", "Remove…"), role: .destructive) { deleting = m }.accessibilityLabel(store.t("Xóa \(m.name)", "Remove \(m.name)"))
                } label: {
                    Text(m.name)
                    if let seen = m.seen {
                        Text(store.t("Vào lần cuối ", "Last seen ") + Date(timeIntervalSince1970: TimeInterval(seen)).formatted(.dateTime.day().month().hour().minute().locale(Locale(identifier: store.lang.rawValue))))
                    } else {
                        Text(store.t("Chưa vào lần nào", "Has not joined yet"))
                    }
                }
            }
            HStack {
                TextField(store.t("Tên thành viên", "Member name"), text: $name, prompt: Text(store.t("Tên đồng nghiệp", "Colleague’s name")))
                    .labelsHidden().textFieldStyle(.roundedBorder).onSubmit(add)
                Button(store.t("Thêm và lấy mã", "Add and get a code"), action: add).disabled(name.allSatisfy(\.isWhitespace))
            }
        } header: {
            Text(store.t("Thành viên", "Members"))
        } footer: {
            Text(store.t("Mỗi người có một mã riêng. Câu hỏi được trả lời lần lượt, câu của bạn luôn được ưu tiên.",
                "Everyone gets their own code. Questions are answered one at a time, and yours go first."))
        }
    }

    private func add() {
        guard !name.allSatisfy(\.isWhitespace) else { return }
        store.send(.addMember(name))
        name = ""
    }

    private func missing(_ team: Team) -> Bool { route != .local && !team.available.contains(route) }

    private var install: String {
        route == .tailscale
            ? store.t("Máy này chưa cài Tailscale, hoặc Gearo chưa tìm thấy.", "Tailscale is not installed on this Mac, or Gearo could not find it.")
            : store.t("Máy này chưa cài cloudflared, hoặc Gearo chưa tìm thấy.", "cloudflared is not installed on this Mac, or Gearo could not find it.")
    }

    private func label(_ r: Route) -> String {
        switch r {
        case .tailscale: store.t("Tailscale (nên dùng)", "Tailscale (recommended)")
        case .cloudflare: "Cloudflare Tunnel"
        case .local: store.t("Chỉ máy này, để xem thử", "This Mac only, to try it out")
        }
    }

    private func reach(_ r: Route) -> String {
        switch r {
        case .tailscale: store.t("Chỉ người trong mạng Tailscale của bạn mới mở được. Đường truyền được mã hóa.", "Only people in your Tailscale network can open it. The connection is encrypted.")
        case .cloudflare: store.t("Mở được từ bất kỳ đâu có Internet. Địa chỉ đổi mỗi lần mở.", "Works from anywhere on the Internet. The address changes every time.")
        case .local: store.t("Chỉ trình duyệt trên máy này mở được.", "Only a browser on this Mac can open it.")
        }
    }
}

/// Mã chỉ hiện một lần; máy chỉ giữ bản băm.
private struct InviteSheet: View {
    @Environment(Store.self) private var store
    @Environment(\.dismiss) private var dismiss
    let invite: Invite

    var body: some View {
        let url = store.status?.team.state == .ready ? store.status?.team.url : nil
        VStack(alignment: .leading, spacing: 14) {
            Text(store.t("Mã vào của \(invite.name)", "Code for \(invite.name)")).font(.title2.bold()).accessibilityAddTraits(.isHeader)
            Text(invite.code).font(.title3.monospaced()).textSelection(.enabled)
                .padding(12).frame(maxWidth: .infinity).background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 8))
            Text(url == nil
                ? store.t("Gửi mã này cho \(invite.name). Khi nhóm mở, họ vào địa chỉ của nhóm rồi nhập mã.", "Send this code to \(invite.name). Once the team is open, they go to its address and enter the code.")
                : store.t("Gửi liên kết mời cho \(invite.name), mở ra là vào thẳng. Ai có liên kết này cũng vào được bằng tên \(invite.name), nên hãy gửi riêng.",
                    "Send the invite link to \(invite.name); it signs them in directly. Anyone with the link can sign in as \(invite.name), so send it privately."))
            Text(store.t("Mã chỉ hiện một lần. Lỡ mất thì cấp mã mới.", "The code is shown only once. If it gets lost, issue a new one.")).foregroundStyle(.secondary)
            HStack {
                CopyButton(title: store.t("Sao chép mã", "Copy code")) { invite.code }
                if let url { CopyButton(title: store.t("Sao chép liên kết mời", "Copy invite link")) { url + "/#" + invite.code } }
                Spacer()
                Button(store.t("Xong", "Done")) { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20).frame(width: 480)
    }
}
