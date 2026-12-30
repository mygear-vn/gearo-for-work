import AVFoundation
import AppKit
import GearoKit
import Observation

/// Nơi âm thanh tới. Test đưa file vào thay cho micro.
protocol AudioSource: AnyObject {
    var name: String { get }
    /// `lost` được gọi khi thiết bị đổi hoặc bị rút.
    func open(_ sink: AudioSink, lost: @escaping @Sendable () -> Void) throws
    func close()
}

/// Micro đang chọn trong Cài đặt hệ thống. Chỉ bật giữa `open` và `close`.
final class Microphone: AudioSource {
    struct Missing: Error {}
    private var engine: AVAudioEngine?
    private var observer: NSObjectProtocol?

    var name: String { AVCaptureDevice.default(for: .audio)?.localizedName ?? "" }

    func open(_ sink: AudioSink, lost: @escaping @Sendable () -> Void) throws {
        close()
        let engine = AVAudioEngine()
        let input = engine.inputNode
        guard input.outputFormat(forBus: 0).sampleRate > 0, input.outputFormat(forBus: 0).channelCount > 0 else { throw Missing() }
        input.installTap(onBus: 0, bufferSize: 4096, format: nil) { @Sendable buffer, _ in sink.write(buffer) }
        observer = NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil) { @Sendable note in
            // Engine tự dừng khi thiết bị đổi; còn chạy thì không cần nối lại.
            if (note.object as? AVAudioEngine)?.isRunning != true { lost() }
        }
        self.engine = engine
        do { try engine.start() } catch {
            close()
            throw error
        }
    }

    func close() {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        engine?.inputNode.removeTap(onBus: 0)
        engine?.stop()
        (engine, observer) = (nil, nil)
    }
}

/// Ghi âm thanh ra file AAC (ADTS), một kênh, khoảng 22 MB mỗi giờ.
/// Mỗi khung ADTS tự đọc được, nên app tắt đột ngột vẫn còn phần đã ghi; M4A thì mất cả file.
final class AudioSink: @unchecked Sendable {
    struct Reading {
        var seconds = 0.0
        /// Đỉnh âm lượng từ lần đọc trước, 0 tới 1.
        var peak: Float = 0
        var failed = false
    }

    private let lock = NSLock()
    private var file: AVAudioFile?
    private var converter: AVAudioConverter?
    private var frames: AVAudioFramePosition = 0
    private var peak: Float = 0
    private var failed = false
    private let format: AVAudioFormat

    init(_ url: URL) throws {
        let file = try AVAudioFile(
            forWriting: url,
            settings: [AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 24_000, AVNumberOfChannelsKey: 1, AVEncoderBitRateKey: 48_000],
            commonFormat: .pcmFormatFloat32, interleaved: false)
        (self.file, format) = (file, file.processingFormat)
    }

    /// Gọi từ luồng âm thanh.
    func write(_ buffer: AVAudioPCMBuffer) {
        lock.lock()
        defer { lock.unlock() }
        guard let file, !failed, buffer.frameLength > 0 else { return }
        guard let mono = mixed(buffer) else { return failed = true }
        // Đổi micro giữa chừng có thể đổi tần số lấy mẫu.
        if converter?.inputFormat != mono.format { converter = AVAudioConverter(from: mono.format, to: format) }
        let room = AVAudioFrameCount(Double(mono.frameLength) * format.sampleRate / mono.format.sampleRate) + 1024
        guard let converter, let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: room) else { return failed = true }
        nonisolated(unsafe) var next: AVAudioPCMBuffer? = mono
        var error: NSError?
        converter.convert(to: out, error: &error) { _, status in
            defer { next = nil }
            status.pointee = next == nil ? .noDataNow : .haveData
            return next
        }
        do {
            if let error { throw error }
            if out.frameLength > 0 { try file.write(from: out) }
            frames += AVAudioFramePosition(out.frameLength)
        } catch { failed = true }
    }

    /// Trung bình các kênh, vì bộ chuyển đổi bỏ bớt kênh khi micro có nhiều hơn hai kênh.
    private func mixed(_ b: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        guard let from = b.floatChannelData,
            let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: b.format.sampleRate, channels: 1, interleaved: false),
            let mono = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: b.frameLength), let to = mono.floatChannelData?[0]
        else { return nil }
        mono.frameLength = b.frameLength
        let channels = Int(b.format.channelCount)
        for i in 0..<Int(b.frameLength) {
            var sum: Float = 0
            for c in 0..<channels { sum += b.format.isInterleaved ? from[0][i * channels + c] : from[c][i] }
            to[i] = sum / Float(channels)
            peak = max(peak, abs(to[i]))
        }
        return mono
    }

    func read() -> Reading {
        lock.lock()
        defer { (peak, _) = (0, lock.unlock()) }
        return Reading(seconds: Double(frames) / format.sampleRate, peak: peak, failed: failed)
    }

    func close() {
        lock.lock()
        defer { lock.unlock() }
        file = nil
    }
}

/// Ghi âm cuộc họp. Micro chỉ bật trong trạng thái `recording`; tạm dừng cũng tắt micro.
@MainActor @Observable
final class Recorder {
    enum State { case idle, starting, recording, paused }
    /// Lý do cần báo cho người dùng.
    enum Problem { case denied, noMicrophone, disconnected, diskFull, writeFailed, nothingRecorded }

    private(set) var state = State.idle
    private(set) var seconds = 0
    private(set) var level: Float = 0
    /// Đã lâu không nghe thấy gì.
    private(set) var quiet = false
    private(set) var microphone = ""
    var problem: Problem?
    var active: Bool { state != .idle }

    /// Gửi bản ghi cho lõi đọc.
    @ObservationIgnored var deliver: (_ path: String, _ workspace: String) -> Void = { _, _ in }

    @ObservationIgnored private let source: AudioSource
    @ObservationIgnored private let allowed: () async -> Bool
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored let folder: URL
    @ObservationIgnored private var sink: AudioSink?
    @ObservationIgnored private var url: URL?
    @ObservationIgnored private var workspace = ""
    @ObservationIgnored private var ticker: Task<Void, Never>?
    @ObservationIgnored private var awake: NSObjectProtocol?
    /// Số giây đã ghi ở lần xem trước, lúc có âm thanh mới, lúc nghe thấy tiếng.
    @ObservationIgnored private var heard = 0.0
    @ObservationIgnored private var moved = ContinuousClock.now
    @ObservationIgnored private var loud = ContinuousClock.now
    @ObservationIgnored private var retried = false

    static let minimumSpace: Int64 = 500 << 20
    private static let key = "recordings.pending"

    /// Thư mục Nhạc không bị macOS hỏi thêm quyền, và người dùng tự mở được.
    init(
        source: AudioSource = Microphone(), folder: URL = URL.musicDirectory.appending(path: "Gearo for Work"), defaults: UserDefaults = .standard,
        allowed: @escaping () async -> Bool = { await AVCaptureDevice.requestAccess(for: .audio) }
    ) {
        (self.source, self.folder, self.defaults, self.allowed) = (source, folder, defaults, allowed)
    }

    func start(workspace: String) async {
        guard state == .idle else { return }
        (state, problem) = (.starting, nil)
        guard await allowed() else { return fail(.denied) }
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let space = try folder.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]).volumeAvailableCapacityForImportantUsage
            if let space, space < Self.minimumSpace { return fail(.diskFull) }
            let url = Self.free(folder, .now)
            (sink, self.url, self.workspace) = (try AudioSink(url), url, workspace)
        } catch { return fail(.writeFailed) }
        (seconds, level, heard) = (0, 0, 0)
        if let url { pending.append([url.path, workspace]) }
        guard connect() else {
            discard()
            return fail(.noMicrophone)
        }
        awake = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleSystemSleepDisabled], reason: "Ghi âm cuộc họp")
        NSApplication.shared.dockTile.badgeLabel = "●"
    }

    func pause() {
        guard state == .recording else { return }
        disconnect()
        (state, level, quiet) = (.paused, 0, false)
    }

    func resume() {
        guard state == .paused else { return }
        problem = nil
        if !connect() { problem = .noMicrophone }
    }

    /// Đóng file. `deliver` là false khi app đang thoát: lần mở sau sẽ đọc tiếp.
    func stop(deliver now: Bool = true) {
        guard state == .recording || state == .paused, let url, let sink else { return }
        disconnect()
        let empty = sink.read().seconds < 0.5
        sink.close()
        if empty {
            discard()
            return fail(.nothingRecorded)
        }
        reset()
        if now { deliver(url.path, workspace) }
    }

    /// Gửi lại các bản ghi chưa đọc xong ở lần chạy trước, kể cả khi app bị tắt giữa chừng.
    func recover() {
        let waiting = pending.filter { $0.count == 2 && FileManager.default.fileExists(atPath: $0[0]) }
        pending = waiting
        for p in waiting where p[0] != url?.path { deliver(p[0], p[1]) }
    }

    /// Lõi đã đọc hết các file được gửi, dù thành công hay báo lỗi.
    func settled() { pending.removeAll { $0.first != url?.path } }

    // MARK: Bên trong

    private var pending: [[String]] {
        get { defaults.array(forKey: Self.key) as? [[String]] ?? [] }
        set { defaults.set(newValue, forKey: Self.key) }
    }

    private func connect() -> Bool {
        guard let sink else { return false }
        do {
            try source.open(sink) { [weak self] in Task { @MainActor in self?.reconnect() } }
        } catch { return false }
        (state, moved, loud, retried, microphone) = (.recording, .now, .now, false, source.name)
        ticker?.cancel()
        ticker = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(150))
                guard !Task.isCancelled, let self else { return }
                tick()
            }
        }
        return true
    }

    private func disconnect() {
        ticker?.cancel()
        ticker = nil
        source.close()
    }

    /// Micro bị đổi hoặc rút: nối sang micro đang chọn, không được thì tạm dừng và báo.
    private func reconnect() {
        guard state == .recording else { return }
        disconnect()
        if !connect() { (state, level, quiet, problem) = (.paused, 0, false, .disconnected) }
    }

    private func tick() {
        guard let now = sink?.read() else { return }
        if now.failed {
            stop()
            return problem = .writeFailed
        }
        if now.seconds > heard {
            (heard, moved, retried) = (now.seconds, .now, false)
        } else if moved.duration(to: .now) > .seconds(3) {
            // Micro im hẳn, ví dụ sau khi máy ngủ: nối lại một lần rồi mới tạm dừng.
            if retried {
                pause()
                return problem = .disconnected
            }
            reconnect()
            retried = true
        }
        if seconds != Int(now.seconds) { seconds = Int(now.seconds) }
        // Từ -50 dB tới 0 dB trải đều trên thanh mức.
        let bar = min(1, max(0, 1 + 20 * log10(max(now.peak, 1e-6)) / 50))
        if bar > 0.1 { loud = .now }
        if level != bar { level = bar }
        let silent = loud.duration(to: .now) > .seconds(10)
        if quiet != silent { quiet = silent }
    }

    private func fail(_ p: Problem) {
        reset()
        problem = p
    }

    /// Bỏ file rỗng vừa tạo.
    private func discard() {
        guard let url else { return }
        sink?.close()
        try? FileManager.default.removeItem(at: url)
        pending.removeAll { $0.first == url.path }
    }

    private func reset() {
        if let awake { ProcessInfo.processInfo.endActivity(awake) }
        NSApplication.shared.dockTile.badgeLabel = nil
        (state, sink, url, awake, level, quiet) = (.idle, nil, nil, nil, 0, false)
    }

    /// "Cuộc họp 2026-12-30 14.05.aac", thêm số nếu trùng.
    static func free(_ folder: URL, _ date: Date) -> URL {
        let c = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day, .hour, .minute], from: date)
        let name = String(format: "Cuộc họp %04d-%02d-%02d %02d.%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0, c.hour ?? 0, c.minute ?? 0)
        var url = folder.appending(path: name + ".aac"), n = 2
        while FileManager.default.fileExists(atPath: url.path) { (url, n) = (folder.appending(path: "\(name) (\(n)).aac"), n + 1) }
        return url
    }
}
