import SwiftUI

/// Bộ chuyển động dùng chung ba nền tảng, xem docs/chuyen-dong.md. Đổi số thì đổi cả ở đó.
/// Chữ đang viết không có hiệu ứng riêng: nó tới mỗi 24 ms và phải đọc được ngay.
enum Motion {
    /// Đổi trang, hiện thanh lỗi.
    static let page = Animation.easeOut(duration: 0.18)
    /// Tin nhắn mới trồi lên.
    static let message = Animation.spring(duration: 0.28, bounce: 0)
    /// Nút Gửi thành Dừng, đổi trạng thái nhỏ.
    static let control = Animation.easeOut(duration: 0.15)
}

/// Trồi lên 8 pt và hiện dần; chỉ hiện dần khi người dùng bật Giảm chuyển động.
struct Rise: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduce
    let hidden: Bool

    func body(content: Content) -> some View {
        content.opacity(hidden ? 0 : 1).offset(y: hidden && !reduce ? 8 : 0)
    }
}

extension AnyTransition {
    static var rise: AnyTransition {
        .asymmetric(insertion: .modifier(active: Rise(hidden: true), identity: Rise(hidden: false)), removal: .opacity)
    }
}
