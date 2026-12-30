import GearoKit
import SwiftUI

extension Recorder {
    /// Chuyển ghi âm thành chữ cần macOS 26.
    static var supported: Bool {
        if #available(macOS 26, *) { true } else { false }
    }

    func begin(_ store: Store) {
        guard let workspace = store.settings?.workspace else { return }
        Task { await start(workspace: workspace) }
    }

    /// Mở mục Tài liệu, nơi bản ghi vừa lưu hiện ra cùng nút Viết biên bản.
    func finish(_ store: Store) {
        stop()
        if problem == nil { store.page = .documents }
    }

    func showFolder() {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        NSWorkspace.shared.open(folder)
    }
}

struct RecordButton: View {
    @Environment(Store.self) private var store
    @Environment(Recorder.self) private var recorder

    var body: some View {
        Button(store.t("Ghi âm cuộc họp", "Record a meeting"), systemImage: "mic") { recorder.begin(store) }
            .disabled(recorder.active || !Recorder.supported || store.settings == nil)
            .help(Recorder.supported
                ? store.t("Bật micro và ghi vào file trên máy này. Người họp qua tai nghe sẽ không được ghi.",
                    "Turns on the microphone and records to a file on this Mac. People you hear through headphones are not recorded.")
                : store.t("Cần macOS 26 trở lên.", "Needs macOS 26 or later."))
    }
}

/// Luôn hiện ở mọi trang khi đang ghi hoặc tạm dừng.
struct RecordingBar: View {
    @Environment(Store.self) private var store
    @Environment(Recorder.self) private var recorder

    var body: some View {
        let paused = recorder.state == .paused
        HStack(spacing: 12) {
            Image(systemName: paused ? "pause.circle.fill" : "record.circle.fill").font(.title2)
                .foregroundStyle(paused ? AnyShapeStyle(.secondary) : AnyShapeStyle(.red)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(paused ? store.t("Đã tạm dừng, micro đang tắt", "Paused, microphone is off") : store.t("Đang ghi âm", "Recording")).fontWeight(.medium)
                    Text(clock(recorder.seconds)).monospacedDigit()
                }
                Text(caption(paused)).font(.callout).foregroundStyle(.secondary).lineLimit(2)
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 8)
            if !paused { LevelMeter() }
            Button(paused ? store.t("Ghi tiếp", "Resume") : store.t("Tạm dừng", "Pause")) { paused ? recorder.resume() : recorder.pause() }
            Button(store.t("Dừng và lưu", "Stop and save")) { recorder.finish(store) }.buttonStyle(.borderedProminent).tint(.brand)
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(.regularMaterial)
        .overlay(alignment: .bottom) { Divider() }
        .animation(Motion.control, value: paused)
        .transition(.move(edge: .top).combined(with: .opacity))
    }

    private func caption(_ paused: Bool) -> String {
        if recorder.quiet { return store.t("Chưa nghe thấy tiếng nói. Hãy kiểm tra micro.", "No sound is coming in. Check the microphone.") }
        if paused { return store.t("Phần đã ghi vẫn còn.", "What you have recorded is safe.") }
        let notice = store.t("Nhớ báo cho mọi người trong cuộc họp.", "Let everyone in the meeting know.")
        return recorder.microphone.isEmpty ? notice : "\(recorder.microphone). \(notice)"
    }
}

/// Tách riêng để mức âm đổi liên tục chỉ vẽ lại thanh này.
private struct LevelMeter: View {
    @Environment(Recorder.self) private var recorder

    var body: some View {
        Capsule().fill(.quaternary).frame(width: 72, height: 6)
            .overlay(alignment: .leading) { Capsule().fill(.green).frame(width: 72 * CGFloat(recorder.level)) }
            .accessibilityHidden(true)
    }
}

/// Báo lỗi ghi âm. Bị chặn quyền thì mở đúng chỗ bật lại.
struct RecordingAlert: ViewModifier {
    @Environment(Store.self) private var store
    @Environment(Recorder.self) private var recorder

    func body(content: Content) -> some View {
        content.alert(
            recorder.problem.map(title) ?? "", isPresented: Binding { recorder.problem != nil } set: { if !$0 { recorder.problem = nil } },
            presenting: recorder.problem
        ) { p in
            if p == .denied {
                Button(store.t("Mở Cài đặt hệ thống", "Open System Settings")) {
                    if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone") { NSWorkspace.shared.open(url) }
                }
                Button(store.t("Để sau", "Not now"), role: .cancel) {}
            } else {
                Button(store.t("Đóng", "Close"), role: .cancel) {}
            }
        } message: { Text(detail($0)) }
    }

    private func title(_ p: Recorder.Problem) -> String {
        switch p {
        case .denied: store.t("Gearo chưa được dùng micro", "Gearo cannot use the microphone")
        case .noMicrophone: store.t("Không mở được micro", "Could not open a microphone")
        case .disconnected: store.t("Mất kết nối với micro", "The microphone was disconnected")
        case .diskFull: store.t("Ổ đĩa gần đầy", "The disk is almost full")
        case .writeFailed: store.t("Không ghi được file âm thanh", "Could not write the audio file")
        case .nothingRecorded: store.t("Chưa ghi được gì", "Nothing was recorded")
        }
    }

    private func detail(_ p: Recorder.Problem) -> String {
        switch p {
        case .denied: store.t("Bật Gearo for Work trong phần Micro rồi bấm ghi lại.", "Turn on Gearo for Work under Microphone, then record again.")
        case .noMicrophone: store.t("Cắm micro hoặc chọn một micro trong Cài đặt hệ thống, mục Âm thanh.", "Plug in a microphone or choose one in System Settings, under Sound.")
        case .disconnected: store.t("Bản ghi đang tạm dừng và phần đã ghi vẫn còn. Kiểm tra micro rồi bấm Ghi tiếp.", "Recording is paused and what you have is safe. Check the microphone, then press Resume.")
        case .diskFull: store.t("Cần còn trống ít nhất 500 MB để ghi âm.", "Recording needs at least 500 MB of free space.")
        case .writeFailed: store.t("Phần đã ghi trước đó, nếu có, nằm trong thư mục ghi âm. Kiểm tra dung lượng ổ đĩa.", "Anything recorded before this is in the recordings folder. Check your free disk space.")
        case .nothingRecorded: store.t("Bản ghi quá ngắn nên không được lưu.", "The recording was too short, so it was not saved.")
        }
    }
}
