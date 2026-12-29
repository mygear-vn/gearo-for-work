import AVFoundation
import Foundation
import Speech

// Chuyển file ghi âm tiếng Việt thành chữ bằng bộ nhận dạng của macOS, ngay trên máy.
// Lõi mở chương trình này trong sandbox không mạng cho từng file: `gearo-asr <file> <kết quả>`.
// Mỗi đoạn xong là một dòng JSON trong file kết quả, tính theo giây. Không ghi gì khác.

struct Line: Encodable, Sendable {
    /// Giây bắt đầu, độ dài cả file, và giây kết thúc của đoạn.
    let page, total, end: Int
    let text: String
}

/// Mã thoát mà lõi hiểu, xem `gfw_service::scan`.
enum Exit: Int32 { case usage = 2, unreadable = 3, noVietnamese = 4, failed = 5 }

func quit(_ code: Exit) -> Never { exit(code.rawValue) }

/// Gom từ thành đoạn chừng nửa phút, xuống dòng ở chỗ người nói ngừng, để trích dẫn chỉ đúng phút giây.
struct Paragraphs {
    let total: Int
    let write: @Sendable (Line) -> Void
    private var start = 0.0, end = 0.0, text = "", line = 0

    init(total: Int, write: @escaping @Sendable (Line) -> Void) { (self.total, self.write) = (total, write) }

    mutating func add(_ word: String, from: Double, to: Double) {
        // Bộ nhận dạng không đặt dấu câu tiếng Việt, nên chỗ ngừng là dấu hiệu duy nhất của hết ý.
        // Giữa câu các từ thường nối liền; dòng đã dài thì một khoảng ngừng ngắn cũng đủ để xuống dòng.
        let pause = from - end
        let stop = pause > 0.4 || (pause > 0.1 && line > 60)
        if !text.isEmpty {
            if from - start > 45 || (from - start > 25 && stop) { flush() } else if stop { (text, line) = (text + "\n", 0) }
        }
        if text.isEmpty { start = from }
        text += word
        line += word.count
        end = to
    }

    mutating func flush() {
        // Bộ nhận dạng viết năm 2027 thành "năm 2.027".
        let clean = text.replacing(/(năm\s+[12])\.(\d{3})(?!\d)/) { "\($0.1)\($0.2)" }
            .split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if !clean.isEmpty { write(Line(page: Int(start), total: total, end: Int(end.rounded(.up)), text: clean.joined(separator: "\n"))) }
        (text, line) = ("", 0)
    }
}

@available(macOS 26, *)
func transcribe(_ audio: AVAudioFile, _ write: @escaping @Sendable (Line) -> Void) async throws {
    guard await DictationTranscriber.installedLocales.contains(where: { $0.language.languageCode == "vi" }) else { quit(.noVietnamese) }
    let transcriber = DictationTranscriber(
        locale: Locale(identifier: "vi-VN"), contentHints: [], transcriptionOptions: [.punctuation], reportingOptions: [],
        attributeOptions: [.audioTimeRange])
    let analyzer = SpeechAnalyzer(modules: [transcriber])
    let total = Int((Double(audio.length) / audio.fileFormat.sampleRate).rounded(.up))
    let reader = Task {
        var paragraphs = Paragraphs(total: total, write: write)
        for try await result in transcriber.results where result.isFinal {
            for run in result.text.runs {
                let time = run.audioTimeRange ?? result.range
                paragraphs.add(String(result.text[run.range].characters), from: time.start.seconds, to: time.end.seconds)
            }
        }
        paragraphs.flush()
    }
    if let end = try await analyzer.analyzeSequence(from: audio) {
        try await analyzer.finalizeAndFinish(through: end)
    } else {
        await analyzer.cancelAndFinishNow()
    }
    try await reader.value
}

let args = CommandLine.arguments
guard args.count == 3, let output = FileHandle(forWritingAtPath: args[2]) else { quit(.usage) }
guard let audio = try? AVAudioFile(forReading: URL(filePath: args[1])), audio.length > 0 else { quit(.unreadable) }
if #available(macOS 26, *) {
    do {
        try await transcribe(audio) { line in
            guard var json = try? JSONEncoder().encode(line) else { quit(.failed) }
            json.append(0x0A)
            guard (try? output.write(contentsOf: json)) != nil else { quit(.failed) }
        }
    } catch {
        quit(.failed)
    }
} else {
    quit(.noVietnamese)
}
