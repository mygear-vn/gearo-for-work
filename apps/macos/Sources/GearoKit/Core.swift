import Foundation

/// Giữ tiến trình `gearo-core`. Đọc, ghi và giải mã đều ở luồng nền.
public final class Core: Sendable {
    /// Số sự kiện chờ giao diện xử lý. Đầy thì ngừng đọc, lõi tự gom chữ lại.
    private static let backlog = 32

    private let process: Process
    private let input: FileHandle
    private let writes = DispatchQueue(label: "vn.mygear.gearo.core.write")
    private let slots = DispatchSemaphore(value: backlog)
    private let exited = DispatchSemaphore(value: 0)
    public let events: AsyncStream<Event>

    public init(executable: URL, environment: [String: String]? = nil) throws {
        // Lõi sập thì việc ghi báo lỗi, không kéo giao diện chết theo.
        signal(SIGPIPE, SIG_IGN)
        let (stdin, stdout) = (Pipe(), Pipe())
        let process = Process()
        process.executableURL = executable
        if let environment { process.environment = environment }
        process.standardInput = stdin
        process.standardOutput = stdout
        let exited = self.exited
        process.terminationHandler = { _ in exited.signal() }
        let (stream, continuation) = AsyncStream.makeStream(of: Event.self)
        events = stream
        self.process = process
        input = stdin.fileHandleForWriting
        try process.run()

        let output = stdout.fileHandleForReading
        let slots = self.slots
        Thread.detachNewThread {
            let decoder = JSONDecoder()
            var buffer = Data()
            while true {
                // Trả về ngay phần đang có; `read(upToCount:)` đợi cho đủ số byte.
                let chunk = output.availableData
                if chunk.isEmpty { break }
                buffer.append(chunk)
                while let end = buffer.firstIndex(of: 0x0A) {
                    let line = buffer[buffer.startIndex..<end]
                    if let event = try? decoder.decode(Event.self, from: line) {
                        slots.wait()
                        continuation.yield(event)
                    } else {
                        // Không in nội dung: có thể là tin nhắn của người dùng.
                        FileHandle.standardError.write(Data("sự kiện lõi không đọc được\n".utf8))
                    }
                    buffer.removeSubrange(buffer.startIndex...end)
                }
            }
            slots.wait()
            continuation.yield(.lost)
            continuation.finish()
        }
    }

    /// Báo đã xử lý xong một sự kiện, nhường chỗ cho sự kiện kế tiếp.
    public func handled() { slots.signal() }

    public func send(_ command: Command) {
        writes.async { [input] in try? input.write(contentsOf: command.line + Data([0x0A])) }
    }

    /// Đóng stdin để lõi lưu nốt và tắt engine. Quá hạn thì buộc tắt. Chặn luồng gọi.
    public func shutdown(timeout: TimeInterval = 6) {
        writes.sync { try? input.close() }
        // Luồng đọc có thể đang đợi chỗ; nhường đủ để nó đọc hết và lõi không bị kẹt khi ghi.
        for _ in 0..<4096 { slots.signal() }
        if exited.wait(timeout: .now() + timeout) == .timedOut { process.terminate() }
    }
}
