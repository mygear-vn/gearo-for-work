import CoreGraphics
import Foundation
import ImageIO
import Vision

// Nhận dạng chữ trong PDF quét và ảnh bằng Vision của macOS, ngay trên máy.
// Lõi mở chương trình này trong sandbox cho từng file: `gearo-ocr <file> <kết quả> [trang,trang…]`.
// Mỗi trang xong là một dòng JSON trong file kết quả, để lõi biết tiến độ. Không ghi gì khác.

/// 300 điểm trên inch, đủ cho chữ nhỏ trong hóa đơn.
let scale: CGFloat = 300 / 72
/// Trang khổ lớn hoặc ảnh rất to được thu lại để không tốn quá nhiều bộ nhớ.
let maxSide: CGFloat = 4200

struct Line: Encodable {
    let page: Int
    /// Tổng số trang sẽ đọc trong lần chạy này.
    let total: Int
    let text: String
}

/// Mã thoát mà lõi hiểu, xem `gfw_service::scan`.
enum Exit: Int32 { case usage = 2, unreadable = 3, noVietnamese = 4, failed = 5 }

func quit(_ code: Exit) -> Never { exit(code.rawValue) }

func render(_ page: CGPDFPage) -> CGImage? {
    var box = page.getBoxRect(.cropBox).size
    if page.rotationAngle % 180 != 0 { box = CGSize(width: box.height, height: box.width) }
    guard box.width > 0, box.height > 0 else { return nil }
    let k = min(scale, maxSide / max(box.width, box.height))
    let size = CGSize(width: max(1, (box.width * k).rounded()), height: max(1, (box.height * k).rounded()))
    guard let c = CGContext(
        data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
    else { return nil }
    c.setFillColor(gray: 1, alpha: 1)
    c.fill(CGRect(origin: .zero, size: size))
    c.interpolationQuality = .high
    // getDrawingTransform không phóng to, nên tự phóng rồi mới áp dụng phần xoay và dời gốc.
    c.scaleBy(x: k, y: k)
    c.concatenate(page.getDrawingTransform(.cropBox, rect: CGRect(origin: .zero, size: box), rotate: 0, preserveAspectRatio: true))
    c.drawPDFPage(page)
    return c.makeImage()
}

/// Ảnh đã xoay đúng chiều theo thông tin của máy chụp.
func picture(_ source: CGImageSource, _ index: Int) -> CGImage? {
    CGImageSourceCreateThumbnailAtIndex(source, index, [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: maxSide,
    ] as CFDictionary)
}

let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
let known = (try? request.supportedRecognitionLanguages()) ?? []
// Không có tiếng Việt thì dừng, vì đọc bằng ngôn ngữ khác sẽ ra chữ mất dấu mà trông như đúng.
guard let vietnamese = known.first(where: { $0.hasPrefix("vi") }) else { quit(.noVietnamese) }
request.recognitionLanguages = [vietnamese, "en-US"]

struct Word {
    let text: String
    let start: CGPoint
    let end: CGPoint
    let height: CGFloat
    var angle: CGFloat { atan2(end.y - start.y, end.x - start.x) }
}

@MainActor func find(_ image: CGImage, _ orientation: CGImagePropertyOrientation) throws -> [Word] {
    try VNImageRequestHandler(cgImage: image, orientation: orientation).perform([request])
    let turned = orientation == .left || orientation == .right
    let size = turned ? CGSize(width: image.height, height: image.width) : CGSize(width: image.width, height: image.height)
    func pixel(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x * size.width, y: p.y * size.height) }
    return (request.results ?? []).compactMap { r in
        guard let text = r.topCandidates(1).first?.string else { return nil }
        let (a, b, top) = (pixel(r.bottomLeft), pixel(r.bottomRight), pixel(r.topLeft))
        return Word(text: text, start: a, end: b, height: hypot(top.x - a.x, top.y - a.y))
    }
}

/// Góc của phần lớn chữ trên trang; cụm dài đáng tin hơn cụm ngắn.
func slant(_ words: [Word]) -> CGFloat {
    let long = words.sorted { hypot($0.end.x - $0.start.x, $0.end.y - $0.start.y) > hypot($1.end.x - $1.start.x, $1.end.y - $1.start.y) }
    let angles = long.prefix(9).map(\.angle).sorted()
    return angles.isEmpty ? 0 : angles[angles.count / 2]
}

@MainActor func recognize(_ image: CGImage) throws -> String {
    var words = try find(image, .up)
    // Trang đặt ngang hoặc ngược: đọc lại theo đúng chiều, vì đọc nghiêng sai dấu nhiều hơn.
    let turn: CGImagePropertyOrientation? = switch slant(words) * 180 / .pi {
    case -45...45: nil
    case 45...135: .right
    case -135 ... -45: .left
    default: .down
    }
    if let turn { words = try find(image, turn) }
    return layout(words)
}

/// Vision trả từng cụm; ghép các cụm cùng hàng để ô bảng và số tiền không rời khỏi tên của nó.
func layout(_ words: [Word]) -> String {
    // Quét lệch một độ là đủ để hai đầu của một hàng rộng rơi vào hai dòng, nên nắn thẳng trước.
    let tilt = -slant(words)
    func straight(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x * cos(tilt) - p.y * sin(tilt), y: p.x * sin(tilt) + p.y * cos(tilt)) }
    let flat = words.map { Word(text: $0.text, start: straight($0.start), end: straight($0.end), height: $0.height) }
    var rows: [[Word]] = []
    for w in flat.sorted(by: { $0.start.y > $1.start.y }) {
        if let last = rows.last?.last, abs(last.start.y - w.start.y) < min(last.height, w.height) / 2 {
            rows[rows.count - 1].append(w)
        } else {
            rows.append([w])
        }
    }
    return rows.map { row in
        let row = row.sorted { $0.start.x < $1.start.x }
        return zip(row, row.dropFirst()).reduce(row[0].text) { text, pair in
            text + (pair.1.start.x - pair.0.end.x > pair.0.height * 1.2 ? " | " : " ") + pair.1.text
        }
    }.joined(separator: "\n")
}

let args = CommandLine.arguments
guard args.count >= 3, let output = FileHandle(forWritingAtPath: args[2]) else { quit(.usage) }
let file = URL(filePath: args[1])
let count: Int
let load: (Int) -> CGImage?
if file.pathExtension.lowercased() == "pdf" {
    guard let pdf = CGPDFDocument(file as CFURL), pdf.isUnlocked else { quit(.unreadable) }
    count = pdf.numberOfPages
    load = { pdf.page(at: $0).flatMap(render) }
} else {
    guard let source = CGImageSourceCreateWithURL(file as CFURL, nil) else { quit(.unreadable) }
    // Chỉ TIFF từ máy quét mới có nhiều trang; các loại khác chỉ đọc ảnh chính.
    let many = ["tif", "tiff"].contains(file.pathExtension.lowercased())
    count = many ? CGImageSourceGetCount(source) : min(1, CGImageSourceGetCount(source))
    load = { picture(source, $0 - 1) }
}
guard count > 0 else { quit(.unreadable) }
let wanted = args.count > 3 ? args[3].split(separator: ",").compactMap { Int($0) }.filter { (1...count).contains($0) } : Array(1...count)
for n in wanted {
    autoreleasepool {
        guard let image = load(n) else { quit(.unreadable) }
        guard let text = try? recognize(image), var json = try? JSONEncoder().encode(Line(page: n, total: wanted.count, text: text)) else { quit(.failed) }
        json.append(0x0A)
        guard (try? output.write(contentsOf: json)) != nil else { quit(.failed) }
    }
}
