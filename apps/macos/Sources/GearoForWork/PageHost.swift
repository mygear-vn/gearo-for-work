import AppKit
import GearoKit
import SwiftUI

/// Mỗi trang nằm trong một khung AppKit riêng và được giữ lại sau lần mở đầu, giống `NSTabViewController`.
/// Trang ẩn không tham gia bố cục hay phím tắt, và Core Animation làm hiệu ứng ngoài luồng chính nên không khựng.
struct PageHost<Content: View>: NSViewRepresentable {
    let page: Page
    @ViewBuilder let content: (Page) -> Content

    func makeNSView(context _: Context) -> PageStack { PageStack() }

    func updateNSView(_ view: PageStack, context _: Context) {
        guard view.page != page else { return }
        view.show(page) { AnyView(content(page)) }
    }
}

final class PageStack: NSView {
    private(set) var page: Page?
    private var hosts: [Page: NSHostingView<AnyView>] = [:]

    func show(_ next: Page, _ make: () -> AnyView) {
        page = next
        if hosts[next] == nil {
            let host = NSHostingView(rootView: make())
            // Khung đi theo cửa sổ, nên không cần đo kích thước nội dung mỗi lần đổi.
            host.sizingOptions = []
            host.safeAreaRegions = []
            (host.frame, host.autoresizingMask, host.wantsLayer) = (bounds, [.width, .height], true)
            host.isHidden = true
            addSubview(host)
            hosts[next] = host
        }
        // Đang ở giữa lượt cập nhật của SwiftUI. Dựng xong trang mới rồi mới bắt đầu hiện.
        DispatchQueue.main.async { self.swap() }
    }

    private func swap() {
        guard let page, let host = hosts[page], host.isHidden else { return }
        let first = hosts.values.allSatisfy(\.isHidden)
        host.alphaValue = first ? 1 : 0
        host.isHidden = false
        host.layoutSubtreeIfNeeded()
        for (p, h) in hosts where p != page { h.isHidden = true }
        NSAnimationContext.runAnimationGroup { c in
            c.duration = Motion.pageSeconds
            c.timingFunction = CAMediaTimingFunction(name: .easeOut)
            host.animator().alphaValue = 1
        }
    }
}
