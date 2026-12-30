import ImageIO
import SwiftUI

/// APNG 20 fps. Hủy tác vụ khi biểu tượng rời màn hình hoặc đổi trạng thái.
struct GearoIcon: View {
    enum Pose: String, CaseIterable {
        case hello, reading, thinking, speaking, success, attention

        var loops: Bool {
            self == .reading || self == .thinking || self == .speaking
        }

        var source: CGImageSource? {
            // Bản .app dùng Contents/Resources, swift run dùng gói tài nguyên SwiftPM.
            let url = Bundle.main.url(forResource: rawValue, withExtension: "png", subdirectory: "Mascots")
                ?? Bundle.module.url(forResource: rawValue, withExtension: "png", subdirectory: "Mascots")
            guard let url else { return nil }
            return CGImageSourceCreateWithURL(url as CFURL, nil)
        }
    }

    let pose: Pose
    let size: CGFloat
    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.scenePhase) private var phase
    @State private var frame: CGImage?

    private struct Playback: Equatable {
        let pose: Pose
        let animate: Bool
    }

    var body: some View {
        let playback = Playback(pose: pose, animate: !reduce && phase == .active)
        Color.clear.overlay {
            if let frame {
                Image(decorative: frame, scale: 2).resizable().interpolation(.high)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
        .task(id: playback) {
            guard let source = pose.source, CGImageSourceGetCount(source) > 0 else { return }
            repeat {
                for index in 0..<CGImageSourceGetCount(source) {
                    guard !Task.isCancelled else { return }
                    frame = CGImageSourceCreateImageAtIndex(source, index, nil)
                    guard playback.animate else { return }
                    do { try await Task.sleep(for: .milliseconds(50)) } catch { return }
                }
            } while pose.loops
        }
    }
}
