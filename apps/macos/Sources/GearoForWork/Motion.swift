import SwiftUI

/// Bộ chuyển động dùng chung ba nền tảng, xem docs/chuyen-dong.md. Đổi số thì đổi cả ở đó.
/// Chữ đang viết không có hiệu ứng riêng: nó tới mỗi 24 ms và phải đọc được ngay.
enum Motion {
    /// Đổi trang, đổi cuộc trò chuyện, hiện thanh lỗi.
    static let page = Animation.easeOut(duration: pageSeconds)
    static let pageSeconds = 0.18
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

/// Dựng xong rồi mới hiện dần, để việc dựng không ăn mất nửa đầu của hiệu ứng.
struct FadeWhenBuilt: ViewModifier {
    @State private var built = false

    func body(content: Content) -> some View {
        content.opacity(built ? 1 : 0).task {
            // Danh sách lười cần thêm vài nhịp để ổn định chiều cao.
            try? await Task.sleep(for: .milliseconds(30))
            withAnimation(Motion.page) { built = true }
        }
    }
}

extension AnyTransition {
    /// Cái cũ biến mất ngay, để hai lớp chữ không chồng lên nhau trong lúc đổi.
    static var rise: AnyTransition {
        .asymmetric(insertion: .modifier(active: Rise(hidden: true), identity: Rise(hidden: false)), removal: .identity)
    }
}

/// Hàng bấm được ở thanh bên: sáng lên khi trỏ vào, đậm hơn khi nhấn hoặc đang chọn.
struct RowStyle: ButtonStyle {
    let selected: Bool
    @State private var hovering = false

    func makeBody(configuration: Configuration) -> some View {
        let strength = selected || configuration.isPressed ? 1 : hovering ? 0.5 : 0
        configuration.label
            .background(.quaternary.opacity(strength), in: .rect(cornerRadius: 8))
            .onHover { hovering = $0 }
            .animation(Motion.control, value: strength)
    }
}

/// Ô bấm được trong trang Công cụ.
struct TileStyle: ButtonStyle {
    @State private var hovering = false

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: 10)
        configuration.label
            .background(.quaternary.opacity(configuration.isPressed ? 1 : hovering ? 0.75 : 0.4), in: shape)
            .contentShape(shape)
            .onHover { hovering = $0 }
            .animation(Motion.control, value: hovering).animation(Motion.control, value: configuration.isPressed)
    }
}

/// Nút tròn của ô nhập. Chưa có gì để gửi thì xám.
struct RoundAction: ButtonStyle {
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(enabled ? AnyShapeStyle(.white) : AnyShapeStyle(.tertiary))
            .background(enabled ? AnyShapeStyle(Color.brand) : AnyShapeStyle(.quaternary), in: .circle)
            .contentShape(.circle)
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
            .animation(Motion.control, value: configuration.isPressed)
            .animation(Motion.control, value: enabled)
    }
}
