import AppKit
import GearoKit
import QuartzCore

/// Số đo khi chạy thử, chỉ in ra stderr khi có biến môi trường; không ghi hay gửi đi đâu.
@MainActor enum Diagnostics {
    private static var link: CADisplayLink?
    private static let frames = Frames()

    static func windowAppeared() {
        let env = ProcessInfo.processInfo.environment
        guard let start = env["GEARO_WORK_TIMING"].flatMap(Double.init) else { return }
        // Sau khi khung hình đầu đã đưa lên màn hình.
        DispatchQueue.main.async {
            CATransaction.setCompletionBlock { log("startup_ms \(Int(Date().timeIntervalSince1970 * 1000 - start))") }
            CATransaction.flush()
        }
        if env["GEARO_WORK_FRAMES"] != nil, let view = NSApp.windows.first(where: { $0.contentView != nil })?.contentView {
            link = view.displayLink(target: frames, selector: #selector(Frames.tick(_:)))
            link?.add(to: .main, forMode: .common)
        }
    }

    #if GEARO_BENCH
        /// Chỉ có trong bản dựng để đo: tự gửi một câu hỏi thử, để phép đo không cần công cụ điều khiển giao diện.
        static func ask(_ store: Store) {
            guard let q = ProcessInfo.processInfo.environment["GEARO_BENCH_ASK"] else { return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                store.show(nil)
                store.draft = q
                store.submit()
            }
            // Đổi trang vài vòng sau khi trả lời xong; vòng đầu gồm cả chi phí dựng lần đầu.
            guard let at = ProcessInfo.processInfo.environment["GEARO_BENCH_TOUR"].flatMap(Double.init) else { return }
            for (i, page) in Array(repeating: [Page.models, .settings, .documents, .chat], count: 3).joined().enumerated() {
                DispatchQueue.main.asyncAfter(deadline: .now() + at + Double(i) * 0.7) {
                    log("page \(page)")
                    store.page = page
                }
            }
            for i in 0..<6 {
                DispatchQueue.main.asyncAfter(deadline: .now() + at + 8.5 + Double(i) * 0.7) {
                    guard !store.conversations.isEmpty else { return }
                    let c = store.conversations[i % min(3, store.conversations.count)]
                    log("chat \(c.title.prefix(20))")
                    store.show(c.id)
                }
            }
        }
    #endif

    fileprivate nonisolated static func log(_ s: String) { FileHandle.standardError.write(Data((s + "\n").utf8)) }

    /// Khoảng cách giữa hai nhịp màn hình là thứ người dùng thấy khi giật. Thời gian CPU của luồng chính
    /// trong nhịp đó cho biết giật do app (gần bằng khoảng cách) hay do máy bận (gần 0).
    fileprivate final class Frames: NSObject {
        let began = CACurrentMediaTime()
        var last = 0.0
        var cpu: UInt64 = 0
        var gaps: [Double] = []
        var work: [Double] = []

        @objc func tick(_: CADisplayLink) {
            let now = CACurrentMediaTime()
            let used = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)
            if last > 0 {
                let (gap, busy) = ((now - last) * 1000, Double(used - cpu) / 1e6)
                gaps.append(gap)
                work.append(busy)
                if gap > 50 { Diagnostics.log(String(format: "gap_ms %.0f cpu_ms %.1f at %.1fs", gap, busy, now - began)) }
            }
            (last, cpu) = (now, used)
            if gaps.count == 1000 {
                Diagnostics.log("frames n 1000 gap_ms \(Self.summary(gaps)) main_cpu_ms \(Self.summary(work))")
                gaps.removeAll(keepingCapacity: true)
                work.removeAll(keepingCapacity: true)
            }
        }

        static func summary(_ values: [Double]) -> String {
            let v = values.sorted()
            return String(format: "p50 %.1f p95 %.1f p99 %.1f max %.1f", v[500], v[950], v[990], v[999])
        }
    }
}
