import AVFoundation
import Foundation
import Testing

@testable import GearoForWork

/// Đưa file ghi âm test (giọng đọc máy) vào như thể từ micro. Test không bao giờ bật micro thật.
private final class FileSource: AudioSource {
    static let fixture = URL(filePath: #filePath).deletingLastPathComponent()
        .appending(path: "../../../../crates/documents/tests/fixtures/ghi-am-du-lieu-test.m4a").standardized
    let name = "Dữ liệu test"
    var opened = 0, isOpen = false, missing = false
    var lost: (@Sendable () -> Void)?
    var sink: AudioSink?

    func open(_ sink: AudioSink, lost: @escaping @Sendable () -> Void) throws {
        if missing { throw Microphone.Missing() }
        (self.sink, self.lost, isOpen, opened) = (sink, lost, true, opened + 1)
    }

    func close() { isOpen = false }

    /// Micro thật có thể có nhiều kênh và tần số khác nhau.
    func play(seconds: Double, rate: Double = 48_000, channels: AVAudioChannelCount = 1) throws {
        let file = try AVAudioFile(forReading: Self.fixture)
        let layout = try #require(AVAudioChannelLayout(layoutTag: kAudioChannelLayoutTag_DiscreteInOrder | channels))
        let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: rate, interleaved: false, channelLayout: layout)
        let mono = try #require(AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1))
        let converter = try #require(AVAudioConverter(from: file.processingFormat, to: mono))
        var left = seconds
        while left > 0 {
            let part = try #require(AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 1600))
            try file.read(into: part)
            let one = try #require(AVAudioPCMBuffer(pcmFormat: mono, frameCapacity: 8192))
            nonisolated(unsafe) var next: AVAudioPCMBuffer? = part
            converter.convert(to: one, error: nil) { _, s in
                defer { next = nil }
                s.pointee = next == nil ? .noDataNow : .haveData
                return next
            }
            let many = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 8192))
            many.frameLength = one.frameLength
            for c in 0..<Int(channels) { many.floatChannelData![c].update(from: one.floatChannelData![0], count: Int(one.frameLength)) }
            sink?.write(many)
            left -= 0.1
        }
    }
}

/// Không ghi gì ra máy của người chạy test.
private final class Memory: UserDefaults {
    private var kept: [String: Any] = [:]
    override func array(forKey key: String) -> [Any]? { kept[key] as? [Any] }
    override func set(_ value: Any?, forKey key: String) { kept[key] = value }
}

@MainActor private final class Bench {
    let source = FileSource()
    let folder = FileManager.default.temporaryDirectory.appending(path: "gearo-rec-\(UUID().uuidString)")
    let defaults = Memory()
    var allowed = true
    var sent: [[String]] = []
    lazy var recorder = make()

    func make() -> Recorder {
        let r = Recorder(source: source, folder: folder, defaults: defaults) { self.allowed }
        r.deliver = { self.sent.append([$0, $1]) }
        return r
    }
    var files: [URL] { (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? [] }
    func clean() { try? FileManager.default.removeItem(at: folder) }
    func wait(_ limit: Duration = .seconds(3), _ done: () -> Bool) async throws {
        let end = ContinuousClock.now + limit
        while !done() {
            try #require(ContinuousClock.now < end, "quá hạn")
            try await Task.sleep(for: .milliseconds(10))
        }
    }
}

private func length(_ url: URL) throws -> Double {
    let f = try AVAudioFile(forReading: url)
    return Double(f.length) / f.fileFormat.sampleRate
}

@MainActor @Test func recordsPausesAndDelivers() async throws {
    let b = Bench(); defer { b.clean() }
    let r = b.recorder
    #expect(!b.source.isOpen, "chưa bấm thì micro không bật")
    await r.start(workspace: "w")
    #expect(r.state == .recording && b.source.isOpen)
    try b.source.play(seconds: 5)
    try await b.wait { r.seconds >= 4 && r.level > 0.3 }
    r.pause()
    #expect(r.state == .paused && !b.source.isOpen, "tạm dừng phải tắt micro")
    r.resume()
    #expect(r.state == .recording && b.source.opened == 2)
    // Micro khác: 16 kHz, bốn kênh.
    try b.source.play(seconds: 3, rate: 16_000, channels: 4)
    r.stop()
    #expect(r.state == .idle && !b.source.isOpen && r.problem == nil)
    let file = try #require(b.files.first)
    #expect(b.sent.count == 1 && b.sent[0][1] == "w" && b.sent[0][0].hasSuffix(file.lastPathComponent))
    #expect(abs(try length(file) - 8) < 0.3)
}

@MainActor @Test func aCrashKeepsWhatWasRecorded() async throws {
    let b = Bench(); defer { b.clean() }
    await b.recorder.start(workspace: "w")
    try b.source.play(seconds: 20)
    // Không gọi stop: file trên đĩa lúc này đúng như khi app bị tắt đột ngột.
    let copy = b.folder.appending(path: "copy.aac")
    try FileManager.default.copyItem(at: try #require(b.files.first), to: copy)
    #expect(try length(copy) > 19)
    let next = b.make()
    next.recover()
    #expect(b.sent.map { $0[1] } == ["w"], "lần mở sau phải đọc tiếp bản ghi dở")
    next.settled()
    next.recover()
    #expect(b.sent.count == 1, "đọc xong thì không gửi lại")
}

@MainActor @Test func quittingLeavesTheRecordingForNextTime() async throws {
    let b = Bench(); defer { b.clean() }
    await b.recorder.start(workspace: "w")
    try b.source.play(seconds: 2)
    b.recorder.stop(deliver: false)
    #expect(b.sent.isEmpty && b.files.count == 1)
    b.make().recover()
    #expect(b.sent.count == 1)
}

@MainActor @Test func refusalsLeaveNothingBehind() async throws {
    let b = Bench(); defer { b.clean() }
    b.allowed = false
    await b.recorder.start(workspace: "w")
    #expect(b.recorder.problem == .denied && b.recorder.state == .idle && b.source.opened == 0 && b.files.isEmpty)
    (b.allowed, b.source.missing) = (true, true)
    await b.recorder.start(workspace: "w")
    #expect(b.recorder.problem == .noMicrophone && b.recorder.state == .idle && b.files.isEmpty)
    b.source.missing = false
    await b.recorder.start(workspace: "w")
    b.recorder.stop()
    #expect(b.recorder.problem == .nothingRecorded && b.files.isEmpty && b.sent.isEmpty)
    b.make().recover()
    #expect(b.sent.isEmpty)
}

@MainActor @Test func aLostMicrophoneReconnectsOrPauses() async throws {
    let b = Bench(); defer { b.clean() }
    let r = b.recorder
    await r.start(workspace: "w")
    try b.source.play(seconds: 2)
    b.source.lost?()
    try await b.wait { b.source.opened == 2 }
    #expect(r.state == .recording, "còn micro khác thì ghi tiếp")
    b.source.missing = true
    b.source.lost?()
    try await b.wait { r.state == .paused }
    #expect(r.problem == .disconnected)
    b.source.missing = false
    r.resume()
    try b.source.play(seconds: 2)
    // Micro im hẳn: nối lại một lần, vẫn im thì tạm dừng.
    let before = b.source.opened
    try await b.wait(.seconds(9)) { r.state == .paused }
    #expect(b.source.opened == before + 1 && !b.source.isOpen)
    r.stop()
    #expect(abs(try length(try #require(b.files.first)) - 4) < 0.3)
}

@MainActor @Test func namesNeverCollide() throws {
    let b = Bench(); defer { b.clean() }
    try FileManager.default.createDirectory(at: b.folder, withIntermediateDirectories: true)
    let first = Recorder.free(b.folder, .now)
    try Data().write(to: first)
    #expect(Recorder.free(b.folder, .now) != first)
}
