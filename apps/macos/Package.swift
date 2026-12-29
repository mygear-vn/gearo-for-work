// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "GearoForWork",
    platforms: [.macOS(.v15)],
    targets: [
        // Giao thức, trạng thái, Markdown: không có giao diện nên thử được bằng test thường.
        .target(name: "GearoKit"),
        .executableTarget(name: "GearoForWork", dependencies: ["GearoKit"]),
        .testTarget(name: "GearoKitTests", dependencies: ["GearoKit", "GearoForWork"]),
    ]
)
