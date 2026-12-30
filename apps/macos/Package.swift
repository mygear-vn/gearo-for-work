// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "GearoForWork",
    platforms: [.macOS(.v15)],
    targets: [
        // Giao thức, trạng thái, Markdown: không có giao diện nên thử được bằng test thường.
        .target(name: "GearoKit"),
        .executableTarget(name: "GearoForWork", dependencies: ["GearoKit"], resources: [.copy("Mascots")]),
        // Nhận dạng chữ trong bản quét, chạy riêng trong sandbox.
        .executableTarget(name: "gearo-ocr", path: "Sources/GearoOCR"),
        // Chuyển ghi âm thành chữ, cũng chạy riêng trong sandbox.
        .executableTarget(name: "gearo-asr", path: "Sources/GearoASR"),
        .testTarget(name: "GearoKitTests", dependencies: ["GearoKit", "GearoForWork"]),
    ]
)
